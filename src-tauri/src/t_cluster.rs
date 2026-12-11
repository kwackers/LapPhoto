use crate::t_common;
use crate::t_person_groups;
use crate::t_sqlite::{self, Face, Person};
use rand::seq::SliceRandom;
use std::collections::HashMap;

/// Clustering progress information
#[derive(Clone, serde::Serialize)]
pub struct ClusterProgress {
    pub phase: String, // "graph", "iterate", "converged", "assign", "thumbnail"
    pub current: usize,
    pub total: usize,
}

/// Calculate cosine distance between two PRE-PARSED embeddings
/// Distance = 1.0 - Cosine Similarity
/// NOTE: Assumes input vectors are already normalized!
fn cosine_distance(emb1: &[f32], emb2: &[f32]) -> f32 {
    // Dot product of normalized vectors = cosine similarity
    let dot_product: f32 = emb1.iter().zip(emb2.iter()).map(|(x, y)| x * y).sum();

    // Clamp similarity to [-1.0, 1.0] to handle floating point errors
    let similarity = dot_product.clamp(-1.0, 1.0);
    1.0 - similarity
}

/// Helper: Parse raw byte embedding to normalized f32 vector
pub(crate) fn parse_embedding(bytes: &[u8]) -> Option<Vec<f32>> {
    // Embedding bytes should be tightly packed f32 values.
    // If not, skip this embedding instead of panicking.
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return None;
    }
    let emb_vec: Vec<f32> = bytes
        .chunks_exact(4)
        .map(|chunk| {
            let arr = [chunk[0], chunk[1], chunk[2], chunk[3]];
            f32::from_le_bytes(arr)
        })
        .collect();

    // Normalize
    let norm: f32 = emb_vec.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm.is_finite() && norm > 0.0 {
        Some(emb_vec.iter().map(|x| x / norm).collect())
    } else {
        None
    }
}

/// Edge in the similarity graph
#[derive(Clone)]
pub(crate) struct Edge {
    pub(crate) to: usize,   // Target node index
    pub(crate) weight: f32, // Edge weight (similarity = 1 - distance)
}

/// Insert edge into candidate list, maintaining at most max_edges entries sorted by weight descending.
/// If list is full and new weight is smaller than the smallest, it is dropped.
fn insert_top_k(candidates: &mut Vec<(usize, f32)>, edge: (usize, f32), max_edges: usize) {
    if candidates.len() < max_edges {
        candidates.push(edge);
        candidates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    } else {
        // Find the smallest weight (last element after sort)
        if let Some(&(_, min_weight)) = candidates.last() {
            if edge.1 > min_weight {
                candidates.pop();
                candidates.push(edge);
                candidates
                    .sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            }
        }
    }
}

/// Run Chinese Whispers clustering on ALL faces
///
/// Memory-optimized:
/// 1. Uses slim face data (id, file_id, embedding_bytes) instead of full Face structs
/// 2. Prunes candidate edges to Top-K during build (not after), bounding memory at N * K_NEIGHBORS
/// 3. Pre-parses all embeddings once to avoid allocations in inner loop
pub fn cluster_faces<F, C>(
    threshold: f32,
    mut progress_fn: F,
    is_cancelled_fn: C,
) -> Result<usize, String>
where
    F: FnMut(ClusterProgress),
    C: Fn() -> bool,
{
    // Manual names and merges anchor their existing faces, even when old/new
    // appearances have no similarity edge. Do not change the DB until calculation succeeds.
    let manual_assignments = {
        let conn = t_sqlite::open_conn()?;
        t_person_groups::manual_assignments(&conn)?
    };

    // 2. Get ALL faces for clustering — slim: (face_id, file_id, embedding_bytes)
    let mut slim_faces = Face::get_all_for_clustering()?;
    let n = slim_faces.len();
    if n == 0 {
        return Ok(0);
    }
    let mut manual_labels = HashMap::new();
    let anchors: Vec<Option<usize>> = slim_faces
        .iter()
        .map(|(id, _, _)| {
            manual_assignments.get(id).map(|person_id| {
                let next = n + manual_labels.len();
                *manual_labels.entry(*person_id).or_insert(next)
            })
        })
        .collect();
    let rejections = {
        let conn = t_sqlite::open_conn()?;
        crate::t_face_review::rejections(&conn)?
    };
    let blocked: Vec<std::collections::HashSet<usize>> = slim_faces
        .iter()
        .map(|(id, _, _)| {
            rejections
                .get(id)
                .into_iter()
                .flatten()
                .filter_map(|person| manual_labels.get(person).copied())
                .collect()
        })
        .collect();
    let label_person: HashMap<usize, i64> = manual_labels
        .into_iter()
        .map(|(person, label)| (label, person))
        .collect();

    // 3. Pre-parse embeddings (do this once)
    let mut parsed_embeddings: Vec<Option<Vec<f32>>> = Vec::with_capacity(n);
    for (_id, _file_id, embedding_bytes) in &mut slim_faces {
        parsed_embeddings.push(embedding_bytes.as_deref().and_then(parse_embedding));
        embedding_bytes.take();
    }

    let Some(graph) = build_graph(
        &slim_faces,
        &parsed_embeddings,
        &anchors,
        threshold,
        &mut progress_fn,
        &is_cancelled_fn,
    ) else {
        return Ok(0);
    };

    // Free graph-building allocations before Chinese Whispers
    drop(parsed_embeddings);

    // 6. Run Chinese Whispers Algorithm
    let Some(labels) = propagate_labels_with_rejections(
        &graph,
        &anchors,
        &blocked,
        &mut progress_fn,
        &is_cancelled_fn,
    ) else {
        return Ok(0);
    };

    // Collect the complete proposal before committing it atomically.
    let mut cluster_map: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, &label) in labels.iter().enumerate() {
        cluster_map.entry(label).or_default().push(i);
    }
    drop(graph);

    const MIN_SAMPLES: usize = t_common::MIN_SAMPLES;
    let valid_clusters: Vec<_> = cluster_map
        .into_iter()
        .filter(|(label, faces)| label_person.contains_key(label) || faces.len() >= MIN_SAMPLES)
        .collect();
    let total_clusters = valid_clusters.len();
    let mut total_assigned = 0;
    let mut proposed = Vec::with_capacity(total_clusters);
    for (cluster_idx, (label, indices)) in valid_clusters.into_iter().enumerate() {
        if is_cancelled_fn() {
            return Ok(0);
        }
        progress_fn(ClusterProgress {
            phase: "assign".into(),
            current: cluster_idx + 1,
            total: total_clusters,
        });
        total_assigned += indices.len();
        proposed.push((
            label_person.get(&label).copied(),
            indices.iter().map(|&i| slim_faces[i].0).collect(),
        ));
    }
    if is_cancelled_fn() {
        return Ok(0);
    }
    {
        let mut conn = t_sqlite::open_conn()?;
        t_person_groups::save_clusters(&mut conn, &proposed)?;
    }
    drop(slim_faces);

    Person::update_missing_thumbnails(
        |current, total| {
            progress_fn(ClusterProgress {
                phase: "thumbnail".into(),
                current,
                total,
            })
        },
        &is_cancelled_fn,
    )?;
    Ok(total_assigned)
}

pub(crate) fn build_graph(
    slim_faces: &[(i64, i64, Option<Vec<u8>>)],
    parsed_embeddings: &[Option<Vec<f32>>],
    anchors: &[Option<usize>],
    threshold: f32,
    progress_fn: &mut impl FnMut(ClusterProgress),
    is_cancelled_fn: &impl Fn() -> bool,
) -> Option<Vec<Vec<Edge>>> {
    const K_NEIGHBORS: usize = t_common::K_NEIGHBORS;
    let n = slim_faces.len();
    // Build K-NN Graph with early Top-K pruning
    //    candidate_lists memory is bounded at N * K_NEIGHBORS entries
    let mut candidate_lists: Vec<Vec<(usize, f32)>> = vec![Vec::new(); n];
    let total_pairs = n.saturating_mul(n.saturating_sub(1)) / 2;
    let mut pairs_done: usize = 0;
    let mut last_pct = 0;

    for i in 0..n {
        // Check for cancellation
        if is_cancelled_fn() {
            return None;
        }

        if let Some(emb_i) = &parsed_embeddings[i] {
            for j in (i + 1)..n {
                if let Some(emb_j) = &parsed_embeddings[j] {
                    // Faces in the same file cannot be edges (prevents merging distinct people in same photo)
                    if slim_faces[i].1 == slim_faces[j].1
                        || matches!((anchors[i], anchors[j]), (Some(a), Some(b)) if a != b)
                    {
                        pairs_done += 1;
                        continue;
                    }

                    let dist = cosine_distance(emb_i, emb_j);

                    if dist < threshold {
                        let weight = 1.0 - dist;
                        // Square weight to punish weak links further
                        let adjusted_weight = weight * weight;

                        insert_top_k(&mut candidate_lists[i], (j, adjusted_weight), K_NEIGHBORS);
                        insert_top_k(&mut candidate_lists[j], (i, adjusted_weight), K_NEIGHBORS);
                    }
                }
                pairs_done += 1;
            }
        } else {
            pairs_done += n.saturating_sub(i + 1);
        }

        // Report progress every 5%
        let current_pct = if total_pairs > 0 {
            pairs_done * 100 / total_pairs
        } else {
            100
        };
        if current_pct >= last_pct + 5 || pairs_done == total_pairs {
            progress_fn(ClusterProgress {
                phase: "graph".to_string(),
                current: current_pct,
                total: 100,
            });
            last_pct = current_pct;
        }
    }

    // 5. Build final graph from pruned candidate lists (edges already Top-K)
    let mut graph: Vec<Vec<Edge>> = vec![Vec::new(); n];

    for (i, candidates) in candidate_lists.iter().enumerate() {
        for &(to, weight) in candidates {
            graph[i].push(Edge { to, weight });
        }
    }

    Some(graph)
}

#[cfg(test)]
fn propagate_labels(
    graph: &[Vec<Edge>],
    anchors: &[Option<usize>],
    progress_fn: &mut impl FnMut(ClusterProgress),
    is_cancelled_fn: &impl Fn() -> bool,
) -> Option<Vec<usize>> {
    propagate_labels_with_rejections(
        graph,
        anchors,
        &vec![std::collections::HashSet::new(); graph.len()],
        progress_fn,
        is_cancelled_fn,
    )
}

pub(crate) fn propagate_labels_with_rejections(
    graph: &[Vec<Edge>],
    anchors: &[Option<usize>],
    blocked: &[std::collections::HashSet<usize>],
    progress_fn: &mut impl FnMut(ClusterProgress),
    is_cancelled_fn: &impl Fn() -> bool,
) -> Option<Vec<usize>> {
    let mut labels: Vec<usize> = anchors
        .iter()
        .enumerate()
        .map(|(i, anchor)| anchor.unwrap_or(i))
        .collect();
    let mut order: Vec<usize> = (0..graph.len()).collect();
    let mut rng = rand::thread_rng();
    let max_iterations = 20;

    for iter in 0..max_iterations {
        // Check for cancellation
        if is_cancelled_fn() {
            return None;
        }

        let mut changed = false;

        progress_fn(ClusterProgress {
            phase: "iterate".to_string(),
            current: iter + 1,
            total: max_iterations,
        });

        order.shuffle(&mut rng);

        for &node in &order {
            if anchors[node].is_some() || graph[node].is_empty() {
                continue;
            }

            // Count weighted votes
            let mut label_weights: HashMap<usize, f32> = HashMap::new();
            for edge in &graph[node] {
                let neighbor_label = labels[edge.to];
                if blocked[node].contains(&neighbor_label) {
                    continue;
                }
                *label_weights.entry(neighbor_label).or_insert(0.0) += edge.weight;
            }

            // Find best label
            let best_label = label_weights
                .into_iter()
                .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
                .map(|(label, _)| label)
                .unwrap_or(labels[node]);

            if labels[node] != best_label {
                labels[node] = best_label;
                changed = true;
            }
        }

        if !changed {
            progress_fn(ClusterProgress {
                phase: "converged".to_string(),
                current: iter + 1,
                total: max_iterations,
            });
            break;
        }
    }

    Some(labels)
}

#[cfg(test)]
mod tests {
    #[test]
    fn graph_respects_cooccurrence_and_different_manual_anchors() {
        let faces = vec![(1, 10, None), (2, 10, None), (3, 20, None), (4, 30, None)];
        let embeddings = vec![Some(vec![1.0, 0.0]); 4];
        let graph = super::build_graph(
            &faces,
            &embeddings,
            &[Some(4), None, Some(5), None],
            0.55,
            &mut |_| {},
            &|| false,
        )
        .unwrap();
        assert!(!graph[0].iter().any(|e| e.to == 1 || e.to == 2));
        assert!(graph[0].iter().any(|e| e.to == 3 && e.weight == 1.0));
        assert!(graph[1].iter().any(|e| e.to == 2));
    }
    #[test]
    fn graph_cancellation_and_missing_embeddings_leave_no_partial_result() {
        let faces = vec![(1, 10, None), (2, 20, None), (3, 30, None)];
        let embeddings = vec![Some(vec![1.0, 0.0]), None, Some(vec![1.0, 0.0])];
        assert!(
            super::build_graph(&faces, &embeddings, &[None; 3], 0.55, &mut |_| {}, &|| true)
                .is_none()
        );
        let mut progress = vec![];
        let graph = super::build_graph(
            &faces,
            &embeddings,
            &[None; 3],
            0.55,
            &mut |p| progress.push(p.current),
            &|| false,
        )
        .unwrap();
        assert!(graph[1].is_empty());
        assert_eq!(graph[0][0].to, 2);
        assert_eq!(progress.last(), Some(&100));
    }

    use super::*;

    #[test]
    fn a_rejected_person_cannot_return_through_an_indirect_similarity_link() {
        let graph = vec![
            vec![Edge { to: 1, weight: 2. }],
            vec![Edge { to: 0, weight: 2. }, Edge { to: 2, weight: 1. }],
            vec![Edge { to: 1, weight: 1. }],
        ];
        let blocked = vec![
            Default::default(),
            Default::default(),
            std::collections::HashSet::from([3]),
        ];
        let labels = propagate_labels_with_rejections(
            &graph,
            &[Some(3), None, None],
            &blocked,
            &mut |_| {},
            &|| false,
        )
        .unwrap();
        assert_eq!(labels[0], 3);
        assert_eq!(labels[1], 3);
        assert_ne!(labels[2], 3);
    }

    #[test]
    fn reindex_keeps_manual_ids_names_and_disconnected_appearances() {
        struct Fixture(std::path::PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                t_sqlite::TEST_DB_PATH.with(|path| path.replace(None));
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let fixture = Fixture(
            std::env::temp_dir().join(format!("lap-person-groups-{}", uuid::Uuid::new_v4())),
        );
        std::fs::create_dir_all(&fixture.0).unwrap();
        let path = fixture.0.join("test.db");
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE persons(id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT,
            cover_face_id INTEGER, thumbnail BLOB, created_at INTEGER, is_manual INTEGER NOT NULL DEFAULT 0);
            CREATE TABLE faces(id INTEGER PRIMARY KEY, file_id INTEGER, person_id INTEGER REFERENCES persons(id) ON DELETE SET NULL,
                embedding BLOB, bbox TEXT);
            INSERT INTO persons(id,name,is_manual) VALUES(10,'Ally',1),(20,'Steve',1),(30,'Person 1',0);").unwrap();
        for (id, person_id, vector) in [
            (1, 10, [1.0_f32, 0.0]),
            (2, 10, [0.0, 1.0]),
            (3, 20, [-1.0, 0.0]),
            (4, 30, [1.0, 0.0]),
        ] {
            let bytes: Vec<u8> = vector.iter().flat_map(|v| v.to_le_bytes()).collect();
            conn.execute(
                "INSERT INTO faces(id,file_id,person_id,embedding) VALUES(?1,?1,?2,?3)",
                rusqlite::params![id, person_id, bytes],
            )
            .unwrap();
        }
        crate::t_migration::migrate_face_review(&conn).unwrap();
        crate::t_migration::migrate_people_state(&conn).unwrap();
        t_sqlite::TEST_DB_PATH
            .with(|test_path| test_path.replace(Some(path.to_string_lossy().into_owned())));
        // Cancellation must not discard the existing group or change its assignments.
        assert_eq!(cluster_faces(0.55, |_| {}, || true).unwrap(), 0);
        assert_eq!(
            conn.query_row("SELECT person_id FROM faces WHERE id=4", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            30
        );
        for threshold in [0.55, 0.45] {
            assert_eq!(cluster_faces(threshold, |_| {}, || false).unwrap(), 4);
            let groups = conn
                .prepare("SELECT id,name FROM persons ORDER BY id")
                .unwrap()
                .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert_eq!(groups, vec![(10, "Ally".into()), (20, "Steve".into())]);
            let assigned = conn
                .prepare("SELECT person_id FROM faces ORDER BY id")
                .unwrap()
                .query_map([], |r| r.get::<_, i64>(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert_eq!(assigned, vec![10, 10, 20, 10]);
        }
        drop(conn);
    }

    #[test]
    fn merged_appearances_stay_together_and_attract_new_faces() {
        // Disconnected younger/older faces share a confirmed identity. New face 2 matches older face 1.
        let graph = vec![
            vec![],
            vec![Edge { to: 2, weight: 0.8 }],
            vec![Edge { to: 1, weight: 0.8 }],
        ];
        assert_eq!(
            propagate_labels(&graph, &[Some(3), Some(3), None], &mut |_| {}, &|| false),
            Some(vec![3, 3, 3])
        );
    }
    #[test]
    fn different_named_people_never_collapse() {
        let graph = vec![
            vec![Edge { to: 1, weight: 1.0 }],
            vec![Edge { to: 0, weight: 1.0 }],
        ];
        assert_eq!(
            propagate_labels(&graph, &[Some(2), Some(3)], &mut |_| {}, &|| false),
            Some(vec![2, 3])
        );
        assert!(propagate_labels(&graph, &[None, None], &mut |_| {}, &|| true).is_none());
    }
}

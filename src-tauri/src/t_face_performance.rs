//! Opt-in, local diagnostics. Inputs are read-only; catalogue writes and crops
//! are measured in a disposable copy, before any Tauri/profile initialization.
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Default, Serialize)]
pub(crate) struct Timing {
    calls: u64,
    micros: u64,
}
#[derive(Default, Serialize)]
pub(crate) struct Timings(pub BTreeMap<&'static str, Timing>);
impl Timings {
    pub fn record(&mut self, stage: &'static str, started: Instant) {
        let timing = self.0.entry(stage).or_default();
        timing.calls += 1;
        timing.micros += started.elapsed().as_micros() as u64;
    }
}

#[derive(Deserialize)]
struct Fixture {
    model_dir: PathBuf,
    database: PathBuf,
    threshold: f32,
    #[serde(default = "repeats")]
    repeats: usize,
    examples: Vec<Example>,
    #[serde(default)]
    matching_sizes: Vec<usize>,
}
fn repeats() -> usize {
    3
}
#[derive(Deserialize)]
struct Example {
    id: String,
    file_path: String,
    thumbnail_path: PathBuf,
    #[serde(default)]
    face_id: Option<i64>,
    #[serde(default)]
    file_id: Option<i64>,
}

pub(crate) fn command_line() -> Option<Result<(), String>> {
    let args: Vec<_> = std::env::args_os().collect();
    if args
        .get(1)
        .is_none_or(|arg| arg != "--benchmark-face-indexing")
    {
        return None;
    }
    Some((|| {
        if args.len() != 4 {
            return Err("Expected --benchmark-face-indexing fixture.json report.json".into());
        }
        let input = Path::new(&args[2]);
        let output = Path::new(&args[3]);
        if input == output {
            return Err("The report must not replace its fixture".into());
        }
        let fixture: Fixture = serde_json::from_slice(&fs::read(input).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let result = run(&fixture);
        let report = match &result {
            Ok(value) => value.clone(),
            Err(error) => json!({"error":error}),
        };
        use std::io::Write;
        let mut output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(output)
            .map_err(|e| e.to_string())?;
        output
            .write_all(&serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        result.map(|_| ())
    })())
}

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn run(fixture: &Fixture) -> Result<Value, String> {
    if fixture.repeats == 0 || fixture.repeats > 20 {
        return Err("Use 1 to 20 repetitions".into());
    }
    let scratch_path =
        std::env::temp_dir().join(format!("lap-face-performance-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&scratch_path).map_err(|e| e.to_string())?;
    let scratch = Scratch(scratch_path);
    let source = Connection::open_with_flags(&fixture.database, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| e.to_string())?;
    let copy_path = scratch.0.join("catalogue.db");
    // VACUUM INTO gives a consistent copy even if the supplied snapshot uses WAL.
    source
        .execute("VACUUM INTO ?1", [copy_path.to_string_lossy().as_ref()])
        .map_err(|e| e.to_string())?;
    drop(source);
    let mut conn = Connection::open(&copy_path).map_err(|e| e.to_string())?;
    conn.execute_batch("PRAGMA journal_mode=WAL;PRAGMA synchronous=NORMAL;PRAGMA foreign_keys=ON;")
        .map_err(|e| e.to_string())?;
    let mut engine = crate::t_face::FaceEngine::new();
    let started = Instant::now();
    engine.load_models_from_dir(&fixture.model_dir)?;
    let models_ms = started.elapsed().as_secs_f64() * 1000.0;
    let mut images = vec![];
    for example in &fixture.examples {
        if !crate::t_utils::content_readable(&example.file_path) {
            return Err(format!(
                "Example {} needs a readable local original",
                example.id
            ));
        }
        for repeat in 0..fixture.repeats {
            for fast_resize in [false, true] {
                engine.fast_detail_resize = fast_resize;
                engine.timings = Some(Timings::default());
                let started = Instant::now();
                let bytes = fs::read(&example.thumbnail_path).map_err(|e| e.to_string())?;
                engine.record_time("preview_read", started);
                let started = Instant::now();
                let (faces, dimensions) =
                    engine.process_image_from_bytes(&bytes, Some(&example.file_path))?;
                let process_ms = started.elapsed().as_secs_f64() * 1000.0;
                let database_write_ms = if let Some(file) = example.file_id {
                    let old_status: Option<i32> = conn
                        .query_row("SELECT has_faces FROM afiles WHERE id=?1", [file], |r| {
                            r.get(0)
                        })
                        .map_err(|e| e.to_string())?;
                    let last: i64 = conn
                        .query_row("SELECT COALESCE(MAX(id),0) FROM faces", [], |r| r.get(0))
                        .map_err(|e| e.to_string())?;
                    let started = Instant::now();
                    crate::t_sqlite::Face::mark_scanned_with_conn(
                        &conn,
                        file,
                        if faces.is_empty() { 2 } else { 1 },
                    )?;
                    for face in &faces {
                        crate::t_sqlite::Face::add_with_conn(&conn, file, "{}", &face.embedding)?;
                    }
                    let ms = started.elapsed().as_secs_f64() * 1000.0;
                    conn.execute("DELETE FROM faces WHERE id>?1", [last])
                        .map_err(|e| e.to_string())?;
                    conn.execute(
                        "UPDATE afiles SET has_faces=?1 WHERE id=?2",
                        rusqlite::params![old_status, file],
                    )
                    .map_err(|e| e.to_string())?;
                    Some(ms)
                } else {
                    None
                };
                images.push(json!({"id":example.id,"repeat":repeat,"fast_resize":fast_resize,"process_ms":process_ms,"preview_dimensions":dimensions,"database_write_ms":database_write_ms,
                "metrics":engine.timings.take(),"faces":faces}));
            }
        }
    }
    let started = Instant::now();
    let slim = crate::t_sqlite::Face::get_all_for_clustering_with_conn(&conn)?;
    let manual = crate::t_person_groups::manual_assignments(&conn)?;
    let rejected = crate::t_face_review::rejections(&conn)?;
    let read_ms = started.elapsed().as_secs_f64() * 1000.0;
    let mut matching = vec![];
    let matching_sizes = if fixture.matching_sizes.is_empty() {
        vec![1000, 2000, 4000, slim.len()]
    } else {
        fixture.matching_sizes.clone()
    };
    for count in matching_sizes {
        let count = count.min(slim.len());
        if matching.iter().any(|r: &Value| r["faces"] == count) {
            continue;
        }
        let data: Vec<_> = (0..count)
            .map(|i| slim[i * slim.len() / count].clone())
            .collect();
        let started = Instant::now();
        let parsed: Vec<_> = data
            .iter()
            .map(|(_, _, bytes)| bytes.as_deref().and_then(crate::t_cluster::parse_embedding))
            .collect();
        let parse_ms = started.elapsed().as_secs_f64() * 1000.0;
        let mut labels = HashMap::new();
        let anchors: Vec<_> = data
            .iter()
            .map(|(id, _, _)| {
                manual.get(id).map(|person| {
                    let next = count + labels.len();
                    *labels.entry(*person).or_insert(next)
                })
            })
            .collect();
        let blocked: Vec<HashSet<usize>> = data
            .iter()
            .map(|(id, _, _)| {
                rejected
                    .get(id)
                    .into_iter()
                    .flatten()
                    .filter_map(|p| labels.get(p).copied())
                    .collect()
            })
            .collect();
        let started = Instant::now();
        let graph = crate::t_cluster::build_graph(
            &data,
            &parsed,
            &anchors,
            fixture.threshold,
            &mut |_| {},
            &|| false,
        )
        .expect("Not cancelled");
        let graph_ms = started.elapsed().as_secs_f64() * 1000.0;
        let started = Instant::now();
        let assigned = crate::t_cluster::propagate_labels_with_rejections(
            &graph,
            &anchors,
            &blocked,
            &mut |_| {},
            &|| false,
        )
        .expect("Not cancelled");
        let propagation_ms = started.elapsed().as_secs_f64() * 1000.0;
        let mut hash = blake3::Hasher::new();
        for (i, row) in graph.iter().enumerate() {
            for edge in row {
                hash.update(&data[i].0.to_le_bytes());
                hash.update(&data[edge.to].0.to_le_bytes());
                hash.update(&edge.weight.to_bits().to_le_bytes());
            }
        }
        matching.push(json!({"faces":count,"anchored":anchors.iter().filter(|a|a.is_some()).count(),"graph_hash":hash.finalize().to_hex().to_string(),"pairs":count*(count.saturating_sub(1))/2,"parse_ms":parse_ms,"graph_ms":graph_ms,
            "propagation_ms":propagation_ms,"edges":graph.iter().map(|row|row.len()).sum::<usize>(),"labels":assigned.iter().collect::<HashSet<_>>().len()}));
    }
    let before = protected_state(&conn)?;
    let mut groups = HashMap::<i64, (bool, Vec<i64>)>::new();
    {
        let mut stmt=conn.prepare("SELECT p.id,p.is_manual,f.id FROM persons p JOIN faces f ON f.person_id=p.id WHERE f.is_not_face=0 ORDER BY p.id,f.id").map_err(|e|e.to_string())?;
        for row in stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, bool>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?
        {
            let (person, manual, face) = row.map_err(|e| e.to_string())?;
            groups
                .entry(person)
                .or_insert_with(|| (manual, vec![]))
                .1
                .push(face);
        }
    }
    let groups: Vec<_> = groups
        .into_iter()
        .map(|(id, (manual, faces))| (manual.then_some(id), faces))
        .collect();
    let started = Instant::now();
    crate::t_person_groups::save_clusters(&mut conn, &groups)?;
    let commit_ms = started.elapsed().as_secs_f64() * 1000.0;
    if before != protected_state(&conn)? {
        return Err("Unchanged grouping altered protected review state".into());
    }
    let mut portraits = vec![];
    for example in &fixture.examples {
        if let Some(face) = example.face_id {
            let started = Instant::now();
            let first = crate::t_face_preview::thumbnail_with(
                &conn,
                face,
                || Ok(scratch.0.join("crops")),
                |_| None,
            )?;
            let first_ms = started.elapsed().as_secs_f64() * 1000.0;
            let started = Instant::now();
            let cached = crate::t_face_preview::thumbnail_with(
                &conn,
                face,
                || Ok(scratch.0.join("crops")),
                |_| None,
            )?;
            let cached_ms = started.elapsed().as_secs_f64() * 1000.0;
            if first.is_none() || first != cached {
                return Err("Portrait cache did not reuse the original crop".into());
            }
            portraits.push(json!({"id":example.id,"first_ms":first_ms,"cached_ms":cached_ms}));
        }
    }
    Ok(
        json!({"format":1,"models_ms":models_ms,"images":images,"catalogue_read_ms":read_ms,"matching":matching,
        "unchanged_group_commit_ms":commit_ms,"protected_state_unchanged":true,"portraits":portraits}),
    )
}

fn protected_state(conn: &Connection) -> Result<String, String> {
    let mut hash = blake3::Hasher::new();
    for query in [
        "SELECT id,person_id,confirmed,is_not_face,review_revision,last_merge_id FROM faces WHERE confirmed=1 OR is_not_face=1 ORDER BY id",
        "SELECT id,name,is_manual,is_named,is_ignored,thumbnail FROM persons WHERE is_manual=1 ORDER BY id",
        "SELECT * FROM face_rejections ORDER BY face_id,person_id",
    ] {
        let mut stmt = conn.prepare(query).map_err(|e| e.to_string())?;
        let columns = stmt.column_count();
        let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            for i in 0..columns {
                hash.update(
                    format!("{:?}|", row.get_ref(i).map_err(|e| e.to_string())?).as_bytes(),
                );
            }
        }
    }
    Ok(hash.finalize().to_hex().to_string())
}

//! Explicit person names and merges are user decisions, retained during clustering.
use crate::t_sqlite::Person;
use base64::{engine::general_purpose, Engine as _};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::{HashMap, HashSet};

#[derive(serde::Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum RenameResult {
    Renamed { person: Person },
    Conflict { matches: Vec<Person> },
}

fn name_key(name: &str) -> String {
    name.trim().to_lowercase()
}

pub(crate) fn person(conn: &Connection, id: i64) -> Result<Person, String> {
    conn.query_row(
        "SELECT p.id, p.name, COUNT(DISTINCT f.file_id), p.thumbnail, p.is_named, p.is_ignored,
                SUM(CASE WHEN f.confirmed=0 THEN 1 ELSE 0 END)
         FROM persons p LEFT JOIN faces f ON f.person_id=p.id AND f.is_not_face=0 WHERE p.id=?1 GROUP BY p.id",
        [id],
        |row| {
            let thumbnail: Option<Vec<u8>> = row.get(3)?;
            Ok(Person {
                id: row.get(0)?,
                name: row.get(1)?,
                count: Some(row.get(2)?),
                thumbnail: thumbnail.map(|bytes| general_purpose::STANDARD.encode(bytes)),
                is_named: row.get(4)?,
                is_ignored: row.get(5)?,
                unconfirmed_count: row.get(6)?,
            })
        },
    )
    .optional()
    .map_err(|e| e.to_string())?
    .ok_or_else(|| "This person group no longer exists. Please refresh People.".into())
}

pub fn rename(
    conn: &mut Connection,
    id: i64,
    name: &str,
    allow_duplicate: bool,
) -> Result<RenameResult, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 255 {
        return Err("Enter a person name between 1 and 255 characters.".into());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let original = person(&tx, id)?;
    if original.is_ignored { return Err("Restore this ignored person before renaming or merging.".into()); }
    if !allow_duplicate {
        // Search the whole library, including groups outside the current sidebar page/search.
        // Rust lowercase also handles names beyond SQLite's ASCII-only NOCASE collation.
        let mut stmt = tx
            .prepare("SELECT id, name FROM persons WHERE id != ?1 ORDER BY id")
            .map_err(|e| e.to_string())?;
        let candidates = stmt
            .query_map([id], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, Option<String>>(1)?))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let matches = candidates
            .into_iter()
            .filter(|(_, other)| name_key(other.as_deref().unwrap_or("")) == name_key(name))
            .map(|(id, _)| person(&tx, id))
            .collect::<Result<Vec<_>, _>>()?;
        if !matches.is_empty() {
            return Ok(RenameResult::Conflict { matches });
        }
    }
    if !allow_duplicate && original.name.as_deref() == Some(name) {
        return Ok(RenameResult::Renamed { person: original });
    }
    tx.execute(
        "UPDATE persons SET name=?1, is_manual=1, is_named=1 WHERE id=?2",
        params![name, id],
    )
    .map_err(|e| e.to_string())?;
    tx.execute("UPDATE faces SET confirmed=1, review_revision=review_revision+1, last_merge_id=NULL WHERE person_id=?1 AND confirmed=0", [id])
        .map_err(|e| e.to_string())?;
    let person = person(&tx, id)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(RenameResult::Renamed { person })
}

pub fn merge(
    conn: &mut Connection,
    source: i64,
    target: i64,
    expected_name: &str,
) -> Result<Person, String> {
    crate::t_person_merge_history::merge(conn, source, target, expected_name)
}

pub fn manual_assignments(conn: &Connection) -> Result<HashMap<i64, i64>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT f.id, p.id FROM faces f JOIN persons p ON p.id=f.person_id WHERE f.is_not_face=0 AND (f.confirmed=1 OR p.is_ignored=1)",
        )
        .map_err(|e| e.to_string())?;
    let result = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(|e| e.to_string())?
        .collect::<Result<HashMap<_, _>, _>>()
        .map_err(|e| e.to_string());
    result
}

/// Commit a complete clustering result together, preserving manual identities and their IDs.
/// A cancelled calculation never clears the existing People list.
pub fn save_clusters(
    conn: &mut Connection,
    clusters: &[(Option<i64>, Vec<i64>)],
) -> Result<(), String> {
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    // Retain automatic identities whose complete face membership is unchanged.
    // Their representative image is still valid; rebuilding it would decode the
    // same original photo again after every incremental indexing pass.
    let automatic = {
        let mut stmt=tx.prepare("SELECT p.id,f.id FROM persons p LEFT JOIN faces f ON f.person_id=p.id AND f.is_not_face=0 WHERE p.is_manual=0 ORDER BY p.id,f.id").map_err(|e|e.to_string())?;
        let rows=stmt.query_map([],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,Option<i64>>(1)?))).map_err(|e|e.to_string())?;
        let mut members=HashMap::<i64,Vec<i64>>::new();
        for row in rows { let (id,face)=row.map_err(|e|e.to_string())?;let group=members.entry(id).or_default();if let Some(face)=face{group.push(face);} }
        members
    };
    let by_faces:HashMap<Vec<i64>,i64>=automatic.iter().filter(|(_,faces)|!faces.is_empty()).map(|(id,faces)|(faces.clone(),*id)).collect();
    let reused:Vec<Option<i64>>=clusters.iter().map(|(manual,faces)|{
        if manual.is_some(){return None;}
        let mut key=faces.clone();key.sort_unstable();by_faces.get(&key).copied()
    }).collect();
    let retained:HashSet<i64>=reused.iter().flatten().copied().collect();
    tx.execute("UPDATE faces SET person_id=NULL WHERE confirmed=0 AND is_not_face=0 AND (person_id IS NULL OR person_id NOT IN (SELECT id FROM persons WHERE is_ignored=1))", [])
        .map_err(|e| e.to_string())?;
    for id in automatic.keys().filter(|id|!retained.contains(id)) {
        tx.execute("DELETE FROM persons WHERE id=?1",[id]).map_err(|e|e.to_string())?;
    }
    let mut automatic_number = 1;
    for ((manual_id, faces),reused_id) in clusters.iter().zip(reused) {
        let id = if let Some(id) = manual_id {
            let manual: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM persons WHERE id=?1 AND is_manual=1)",
                    [id],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if !manual {
                return Err("A named person changed during clustering.".into());
            }
            *id
        } else if let Some(id)=reused_id { id } else {
            let name = loop {
                let name = format!("Person {automatic_number}");
                automatic_number += 1;
                let exists: bool = tx
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM persons WHERE name=?1)",
                        [&name],
                        |r| r.get(0),
                    )
                    .map_err(|e| e.to_string())?;
                if !exists {
                    break name;
                }
            };
            tx.execute(
                "INSERT INTO persons(name, created_at) VALUES (?1, strftime('%s','now'))",
                [&name],
            )
            .map_err(|e| e.to_string())?;
            tx.last_insert_rowid()
        };
        for face in faces {
            tx.execute(
                "UPDATE faces SET person_id=?1 WHERE id=?2",
                params![id, face],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    tx.commit().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;
            CREATE TABLE persons(id INTEGER PRIMARY KEY, name TEXT, thumbnail BLOB, cover_face_id INTEGER, created_at INTEGER, is_manual INTEGER NOT NULL DEFAULT 0);
            CREATE TABLE faces(id INTEGER PRIMARY KEY, file_id INTEGER, person_id INTEGER REFERENCES persons(id) ON DELETE SET NULL,
                confirmed INTEGER NOT NULL DEFAULT 0, review_revision INTEGER NOT NULL DEFAULT 0, last_merge_id INTEGER);
            INSERT INTO persons(id,name,thumbnail) VALUES(1,'Person 1',x'0102'),(2,'Émilie',x'0304'),(3,'ÉMILIE',NULL);
            INSERT INTO faces(id,file_id,person_id) VALUES(1,10,1),(2,11,1),(3,11,2),(4,12,3);") .unwrap();
        crate::t_migration::migrate_face_review(&conn).unwrap();
        crate::t_migration::migrate_person_merge_history(&conn).unwrap();
        crate::t_migration::migrate_people_state(&conn).unwrap();
        conn
    }
    #[test]
    fn upgrading_preserves_existing_names_and_runs_idempotently() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE persons(id INTEGER PRIMARY KEY, name TEXT);
            INSERT INTO persons VALUES(1,'Ally'),(2,'Person 123'),(3,'Person 1 Jones'),(4,NULL),(5,'Person 0'),(6,'');").unwrap();
        crate::t_migration::migrate_person_groups(&conn).unwrap();
        crate::t_migration::migrate_person_groups(&conn).unwrap();
        let ids = conn
            .prepare("SELECT id FROM persons WHERE is_manual=1 ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get::<_, i64>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(ids, vec![1, 3]);
    }
    #[test]
    fn incremental_clustering_keeps_unchanged_automatic_identity_and_portrait() {
        let mut conn=fixture();
        conn.execute("UPDATE persons SET is_manual=1 WHERE id IN (2,3)",[]).unwrap();
        save_clusters(&mut conn,&[(Some(2),vec![3]),(None,vec![2,1]),(Some(3),vec![4])]).unwrap();
        let kept=person(&conn,1).unwrap();assert_eq!(kept.name.as_deref(),Some("Person 1"));assert_eq!(kept.thumbnail.as_deref(),Some("AQI="));
        conn.execute("INSERT INTO faces(id,file_id) VALUES(5,15)",[]).unwrap();
        save_clusters(&mut conn,&[(Some(2),vec![3]),(None,vec![1,5,2]),(Some(3),vec![4])]).unwrap();
        assert!(person(&conn,1).is_err());
        let assigned:i64=conn.query_row("SELECT person_id FROM faces WHERE id=5",[],|r|r.get(0)).unwrap();
        assert!(person(&conn,assigned).unwrap().thumbnail.is_none());
        assert_eq!(person(&conn,2).unwrap().thumbnail.as_deref(),Some("AwQ="));
    }
    #[test]
    #[ignore = "requires a separate, consistent catalogue snapshot via LAP_THUMBNAIL_BENCHMARK_DB"]
    fn benchmark_unchanged_catalogue_thumbnail_reuse() {
        let source=std::path::PathBuf::from(std::env::var("LAP_THUMBNAIL_BENCHMARK_DB").expect("Snapshot path required"));
        let path=std::env::temp_dir().join(format!("lap-thumbnail-benchmark-{}.db",uuid::Uuid::new_v4()));
        std::fs::copy(source,&path).unwrap();let mut conn=Connection::open(&path).unwrap();
        let before:Vec<(i64,Option<Vec<u8>>)>=conn.prepare("SELECT id,thumbnail FROM persons WHERE EXISTS(SELECT 1 FROM faces WHERE person_id=persons.id AND is_not_face=0) ORDER BY id").unwrap().query_map([],|r|Ok((r.get(0)?,r.get(1)?))).unwrap().collect::<Result<_,_>>().unwrap();
        let groups={
            let mut groups=HashMap::<i64,(bool,Vec<i64>)>::new();
            let mut stmt=conn.prepare("SELECT p.id,p.is_manual,f.id FROM persons p JOIN faces f ON f.person_id=p.id WHERE f.is_not_face=0 ORDER BY p.id,f.id").unwrap();
            for row in stmt.query_map([],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,bool>(1)?,r.get::<_,i64>(2)?))).unwrap(){let (id,manual,face)=row.unwrap();groups.entry(id).or_insert_with(||(manual,vec![])).1.push(face);}
            groups.into_iter().map(|(id,(manual,faces))|(manual.then_some(id),faces)).collect::<Vec<_>>()
        };
        let started=std::time::Instant::now();save_clusters(&mut conn,&groups).unwrap();
        for (id,thumbnail) in &before {assert_eq!(&conn.query_row("SELECT thumbnail FROM persons WHERE id=?1",[id],|r|r.get::<_,Option<Vec<u8>>>(0)).unwrap(),thumbnail);}
        let pending:i64=conn.query_row("SELECT count(*) FROM persons p WHERE is_ignored=0 AND (thumbnail IS NULL OR length(thumbnail)=0) AND EXISTS(SELECT 1 FROM faces f WHERE f.person_id=p.id AND f.is_not_face=0)",[],|r|r.get(0)).unwrap();
        println!("Preserved {} group IDs and portraits; {} active portraits need generation; membership commit {:?}",before.len(),pending,started.elapsed());
        drop(conn);std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn duplicate_rename_returns_all_matches_without_writing() {
        let mut conn = fixture();
        let RenameResult::Conflict { matches } = rename(&mut conn, 1, "  éMILIE ", false).unwrap()
        else {
            panic!()
        };
        assert_eq!(matches.iter().map(|p| p.id).collect::<Vec<_>>(), vec![2, 3]);
        assert_eq!(person(&conn, 1).unwrap().name.as_deref(), Some("Person 1"));
        let RenameResult::Renamed { person: renamed } =
            rename(&mut conn, 1, " Émilie ", true).unwrap()
        else {
            panic!()
        };
        assert_eq!(renamed.name.as_deref(), Some("Émilie"));
        assert_eq!(person(&conn, 2).unwrap().count, Some(1));
        assert_eq!(manual_assignments(&conn).unwrap().len(), 2);
    }
    #[test]
    fn accepting_an_unchanged_generated_name_does_not_pin_the_group() {
        let mut conn = fixture();
        assert!(matches!(
            rename(&mut conn, 1, "Person 1", false).unwrap(),
            RenameResult::Renamed { .. }
        ));
        assert!(manual_assignments(&conn).unwrap().is_empty());
    }
    #[test]
    fn merge_moves_faces_deduplicates_photo_count_and_preserves_target() {
        let mut conn = fixture();
        let merged = merge(&mut conn, 1, 2, "éMILIE").unwrap();
        assert_eq!(merged.count, Some(2)); // file 11 contains a face from both groups
        assert_eq!(merged.thumbnail.as_deref(), Some("AwQ="));
        assert!(person(&conn, 1).is_err());
        assert_eq!(manual_assignments(&conn).unwrap().len(), 3);
        save_clusters(&mut conn, &[(Some(2), vec![1, 2, 3]), (None, vec![4])]).unwrap();
        assert_eq!(person(&conn, 2).unwrap().name.as_deref(), Some("Émilie"));
        assert_eq!(
            manual_assignments(&conn)
                .unwrap()
                .values()
                .copied()
                .collect::<Vec<_>>(),
            vec![2, 2, 2]
        );
    }
    #[test]
    fn stale_or_invalid_merge_and_invalid_clustering_leave_groups_untouched() {
        let mut conn = fixture();
        for (source, target, name) in [
            (1, 1, "Person 1"),
            (99, 2, "Émilie"),
            (1, 99, "Émilie"),
            (1, 2, "Someone else"),
        ] {
            assert!(merge(&mut conn, source, target, name).is_err());
            assert_eq!(person(&conn, 1).unwrap().count, Some(2));
        }
        assert!(save_clusters(&mut conn, &[(Some(99), vec![1])]).is_err());
        assert_eq!(person(&conn, 1).unwrap().count, Some(2));
        assert!(rename(&mut conn, 1, "  ", false).is_err());
        assert!(rename(&mut conn, 99, "Name", false).is_err());
    }
    #[test]
    fn a_failure_after_moving_faces_rolls_back_the_entire_merge() {
        let mut conn = fixture();
        conn.execute_batch(
            "CREATE TRIGGER reject_merge BEFORE DELETE ON persons WHEN OLD.id=1
            BEGIN SELECT RAISE(ABORT, 'test failure'); END;",
        )
        .unwrap();
        assert!(merge(&mut conn, 1, 2, "Émilie").is_err());
        assert_eq!(person(&conn, 1).unwrap().count, Some(2));
        assert_eq!(person(&conn, 2).unwrap().count, Some(1));
        assert!(manual_assignments(&conn).unwrap().is_empty());
    }
}

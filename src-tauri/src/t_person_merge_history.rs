//! Persisted, reversible person merges. Merge ownership markers compose across repeated Undo,
//! while explicit later corrections clear their marker and cannot be silently overwritten.
use crate::t_sqlite::Person;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Serialize, Deserialize)]
struct PersonBefore {
    id: i64,
    name: Option<String>,
    cover: Option<i64>,
    thumbnail: Option<Vec<u8>>,
    created: Option<i64>,
    manual: bool,
    #[serde(default)]
    named: Option<bool>,
}
#[derive(Serialize, Deserialize)]
struct FaceBefore {
    id: i64,
    person: Option<i64>,
    confirmed: bool,
    merge: Option<i64>,
}
#[derive(Serialize, Deserialize, Clone)]
struct RejectionBefore {
    face: i64,
    person: i64,
    merge: Option<i64>,
}
#[derive(Serialize, Deserialize)]
struct Snapshot {
    source: PersonBefore,
    target_manual: bool,
    target_name: Option<String>,
    faces: Vec<FaceBefore>,
    removed_rejections: Vec<RejectionBefore>,
    added_rejections: Vec<i64>,
}
#[derive(Serialize)]
pub struct MergeUndo {
    pub id: i64,
    pub source_name: String,
    pub target_name: String,
    pub face_count: usize,
    pub can_undo: bool,
    pub blocked_reason: Option<String>,
}

fn source(conn: &Connection, id: i64) -> Result<PersonBefore, String> {
    conn.query_row(
        "SELECT id,name,cover_face_id,thumbnail,created_at,is_manual,is_named FROM persons WHERE id=?1",
        [id],
        |r| {
            Ok(PersonBefore {
                id: r.get(0)?,
                name: r.get(1)?,
                cover: r.get(2)?,
                thumbnail: r.get(3)?,
                created: r.get(4)?,
                manual: r.get(5)?,
                named: Some(r.get(6)?),
            })
        },
    )
    .optional()
    .map_err(|e| e.to_string())?
    .ok_or("This person group no longer exists.".into())
}
fn latest_row(conn: &Connection) -> Result<Option<(i64, i64, String, String, Snapshot)>, String> {
    let row:Option<(i64,i64,String,String,String)>=conn.query_row("SELECT id,target_id,source_name,target_name,payload FROM person_merge_history WHERE undone=0 ORDER BY id DESC LIMIT 1",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))
        .optional().map_err(|e|e.to_string())?;
    row.map(|(id, target, source_name, target_name, payload)| {
        Ok((
            id,
            target,
            source_name,
            target_name,
            serde_json::from_str(&payload)
                .map_err(|e| format!("Cannot read merge history: {e}"))?,
        ))
    })
    .transpose()
}
fn validate(conn: &Connection, id: i64, target: i64, snapshot: &Snapshot) -> Result<(), String> {
    if conn.query_row("SELECT is_ignored FROM persons WHERE id=?1",[target],|r|r.get::<_,bool>(0)).optional().map_err(|e|e.to_string())?.unwrap_or(false) {
        return Err("Restore this ignored person before undoing a merge.".into());
    }
    let exists = |person| {
        conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM persons WHERE id=?1)",
            [person],
            |r| r.get::<_, bool>(0),
        )
        .map_err(|e| e.to_string())
    };
    if !exists(target)? {
        return Err("The merged person no longer exists. This merge cannot be undone.".into());
    }
    if exists(snapshot.source.id)? {
        return Err(
            "The original person ID is already in use. This merge cannot be undone.".into(),
        );
    }
    for face in &snapshot.faces {
        let state: Option<(Option<i64>, bool, Option<i64>)> = conn
            .query_row(
                "SELECT person_id,confirmed,last_merge_id FROM faces WHERE id=?1",
                [face.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if state != Some((Some(target), true, Some(id))) {
            return Err("Some faces were corrected or removed after this merge. Undo would overwrite those changes; use face correction to separate them.".into());
        }
    }
    Ok(())
}

pub fn latest(conn: &Connection) -> Result<Option<MergeUndo>, String> {
    let Some((id, target, source_name, target_name, snapshot)) = latest_row(conn)? else {
        return Ok(None);
    };
    let reason = validate(conn, id, target, &snapshot).err();
    let current_name = conn
        .query_row("SELECT name FROM persons WHERE id=?1", [target], |r| {
            r.get::<_, Option<String>>(0)
        })
        .optional()
        .map_err(|e| e.to_string())?
        .flatten();
    Ok(Some(MergeUndo {
        id,
        source_name,
        target_name: current_name.unwrap_or(target_name),
        face_count: snapshot
            .faces
            .iter()
            .filter(|f| f.person == Some(snapshot.source.id))
            .count(),
        can_undo: reason.is_none(),
        blocked_reason: reason,
    }))
}

pub fn merge(
    conn: &mut Connection,
    from: i64,
    to: i64,
    expected_name: &str,
) -> Result<Person, String> {
    merge_group(conn, from, to, expected_name, None, true)
}

/// Explicit group assignment confirms the moved faces, preserving the target's
/// other review decisions. It shares the existing merge history and Undo path.
pub fn assign_group(conn: &mut Connection, from:i64, source_name:&str, to:i64, target_name:&str) -> Result<Person,String> {
    merge_group(conn, from, to, target_name, Some(source_name), false)
}

fn merge_group(conn:&mut Connection, from:i64, to:i64, expected_name:&str, expected_source_name:Option<&str>, confirm_target:bool) -> Result<Person,String> {
    if from == to {
        return Err("Choose a different person group to merge into.".into());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let before = source(&tx, from)?;
    if expected_source_name.is_some_and(|name| before.name.as_deref().unwrap_or("") != name) {
        return Err("This group's name changed. Close Assign and choose the group again.".into());
    }
    let target = source(&tx, to)?;
    let ignored:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM persons WHERE id IN (?1,?2) AND is_ignored=1)",params![from,to],|r|r.get(0)).map_err(|e|e.to_string())?;
    if ignored { return Err("Restore ignored people before merging them.".into()); }
    if target.name.as_deref().unwrap_or("").trim().to_lowercase()
        != expected_name.trim().to_lowercase()
    {
        return Err("The destination person's name changed. Close this dialog and choose the person again.".into());
    }
    let faces = {
        let mut stmt=tx.prepare("SELECT id,person_id,confirmed,last_merge_id FROM faces WHERE person_id=?1 OR (?3 AND person_id=?2 AND confirmed=0) ORDER BY id").map_err(|e|e.to_string())?;
        let rows = stmt
            .query_map(params![from, to, confirm_target], |r| {
                Ok(FaceBefore {
                    id: r.get(0)?,
                    person: r.get(1)?,
                    confirmed: r.get(2)?,
                    merge: r.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        rows
    };
    let participants: HashSet<i64> = {
        let mut stmt = tx
            .prepare("SELECT id FROM faces WHERE person_id IN (?1,?2)")
            .map_err(|e| e.to_string())?;
        let ids = stmt
            .query_map(params![from, to], |r| r.get(0))
            .map_err(|e| e.to_string())?
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?;
        ids
    };
    let removed_rejections = {
        let mut stmt=tx.prepare("SELECT face_id,person_id,last_merge_id FROM face_rejections WHERE person_id=?1 OR (person_id=?2 AND face_id IN (SELECT id FROM faces WHERE person_id IN (?1,?2)))").map_err(|e|e.to_string())?;
        let rows = stmt
            .query_map(params![from, to], |r| {
                Ok(RejectionBefore {
                    face: r.get(0)?,
                    person: r.get(1)?,
                    merge: r.get(2)?,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        rows
    };
    let source_name = before
        .name
        .clone()
        .unwrap_or_else(|| format!("Person {from}"));
    let target_name = target
        .name
        .clone()
        .unwrap_or_else(|| format!("Person {to}"));
    tx.execute("INSERT INTO person_merge_history(target_id,source_name,target_name,payload,created_at) VALUES(?1,?2,?3,'',strftime('%s','now'))",params![to,source_name,target_name]).map_err(|e|e.to_string())?;
    let id = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO person_merge_aliases(source_id,target_id,merge_id) VALUES(?1,?2,?3)",
        params![from, to, id],
    )
    .map_err(|e| e.to_string())?;
    let mut added_rejections = Vec::new();
    for rejection in removed_rejections
        .iter()
        .filter(|r| r.person == from && !participants.contains(&r.face))
    {
        if tx.execute("INSERT OR IGNORE INTO face_rejections(face_id,person_id,last_merge_id) VALUES(?1,?2,?3)",params![rejection.face,to,id]).map_err(|e|e.to_string())?>0{
            added_rejections.push(rejection.face);
        }
    }
    tx.execute("DELETE FROM face_rejections WHERE person_id=?1 AND face_id IN (SELECT id FROM faces WHERE person_id IN (?1,?2))",params![to,from]).map_err(|e|e.to_string())?;
    tx.execute("UPDATE faces SET person_id=?1,confirmed=1,review_revision=review_revision+1,last_merge_id=?2 WHERE person_id=?3 OR (?4 AND person_id=?1 AND confirmed=0)",params![to,id,from,confirm_target]).map_err(|e|e.to_string())?;
    tx.execute("UPDATE persons SET is_manual=1 WHERE id=?1", [to])
        .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM persons WHERE id=?1", [from])
        .map_err(|e| e.to_string())?;
    let snapshot = Snapshot {
        source: before,
        target_manual: target.manual,
        target_name: target.name,
        faces,
        removed_rejections,
        added_rejections,
    };
    tx.execute(
        "UPDATE person_merge_history SET payload=?1 WHERE id=?2",
        params![
            serde_json::to_string(&snapshot).map_err(|e| e.to_string())?,
            id
        ],
    )
    .map_err(|e| e.to_string())?;
    let result = crate::t_person_groups::person(&tx, to)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(result)
}

pub fn undo(conn: &mut Connection, merge_id: i64) -> Result<Person, String> {
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let Some((id, target, _, _, snapshot)) = latest_row(&tx)? else {
        return Err("There are no person merges to undo.".into());
    };
    if id != merge_id {
        return Err("The merge history changed. Reopen Undo and try again.".into());
    }
    validate(&tx, id, target, &snapshot)?;
    let s = &snapshot.source;
    let named=s.named.unwrap_or_else(||crate::t_people_state::legacy_named(s.name.as_deref(),s.manual));
    tx.execute("INSERT INTO persons(id,name,cover_face_id,thumbnail,created_at,is_manual,is_named) VALUES(?1,?2,?3,?4,?5,?6,?7)",params![s.id,s.name,s.cover,s.thumbnail,s.created,s.manual,named]).map_err(|e|e.to_string())?;
    for face in &snapshot.faces {
        tx.execute("UPDATE faces SET person_id=?1,confirmed=?2,last_merge_id=?3,review_revision=review_revision+1 WHERE id=?4",params![face.person,face.confirmed,face.merge,face.id]).map_err(|e|e.to_string())?;
    }
    for face in &snapshot.added_rejections {
        tx.execute(
            "DELETE FROM face_rejections WHERE face_id=?1 AND person_id=?2 AND last_merge_id=?3",
            params![face, target, id],
        )
        .map_err(|e| e.to_string())?;
    }
    for rejection in &snapshot.removed_rejections {
        tx.execute(
            "INSERT OR IGNORE INTO face_rejections(face_id,person_id,last_merge_id)
            SELECT ?1,?2,?3 WHERE EXISTS(SELECT 1 FROM faces WHERE id=?1)",
            params![rejection.face, rejection.person, rejection.merge],
        )
        .map_err(|e| e.to_string())?;
    }
    let name: Option<String> = tx
        .query_row("SELECT name FROM persons WHERE id=?1", [target], |r| {
            r.get(0)
        })
        .map_err(|e| e.to_string())?;
    let has_confirmed: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM faces WHERE person_id=?1 AND confirmed=1)",
            [target],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let manual = snapshot.target_manual || name != snapshot.target_name || has_confirmed;
    tx.execute(
        "UPDATE persons SET is_manual=?1,thumbnail=NULL WHERE id=?2",
        params![manual, target],
    )
    .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM person_merge_aliases WHERE merge_id=?1", [id])
        .map_err(|e| e.to_string())?;
    tx.execute("UPDATE person_merge_history SET undone=1 WHERE id=?1", [id])
        .map_err(|e| e.to_string())?;
    let restored = crate::t_person_groups::person(&tx, s.id)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(restored)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;
            CREATE TABLE persons(id INTEGER PRIMARY KEY AUTOINCREMENT,name TEXT,cover_face_id INTEGER,thumbnail BLOB,created_at INTEGER,is_manual INTEGER NOT NULL DEFAULT 0);
            CREATE TABLE faces(id INTEGER PRIMARY KEY,file_id INTEGER,person_id INTEGER REFERENCES persons(id) ON DELETE SET NULL);
            INSERT INTO persons(id,name,cover_face_id,thumbnail,is_manual) VALUES(1,'Person 1',1,x'0102',0),(2,'Ally',3,x'0304',1),(3,'Gary',4,NULL,1);
            INSERT INTO faces VALUES(1,10,1),(2,11,1),(3,12,2),(4,13,3),(5,14,NULL),(6,15,NULL);").unwrap();
        crate::t_migration::migrate_face_review(&conn).unwrap();
        crate::t_migration::migrate_person_merge_history(&conn).unwrap();
        crate::t_migration::migrate_people_state(&conn).unwrap();
        conn
    }
    fn assignments(conn: &Connection) -> Vec<(i64, Option<i64>, bool)> {
        conn.prepare("SELECT id,person_id,confirmed FROM faces ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }
    fn rejected(conn: &Connection) -> Vec<(i64, i64)> {
        conn.prepare("SELECT face_id,person_id FROM face_rejections ORDER BY face_id,person_id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }
    #[test]
    fn undo_restores_original_group_identity_cover_and_face_confirmations() {
        let mut conn = fixture();
        let before = assignments(&conn);
        merge(&mut conn, 1, 2, "Ally").unwrap();
        let history = latest(&conn).unwrap().unwrap();
        assert_eq!(history.face_count, 2);
        assert!(history.can_undo);
        let restored = undo(&mut conn, history.id).unwrap();
        assert_eq!(restored.id, 1);
        assert_eq!(restored.name.as_deref(), Some("Person 1"));
        assert_eq!(restored.thumbnail.as_deref(), Some("AQI="));
        assert_eq!(assignments(&conn), before);
        assert!(latest(&conn).unwrap().is_none());
        assert_eq!(
            conn.query_row("SELECT review_revision FROM faces WHERE id=1", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            2
        );
    }

    #[test]
    fn whole_group_assignment_confirms_only_moved_faces_and_is_undoable_beyond_review_batch_limit() {
        let mut conn=fixture();
        conn.execute("UPDATE faces SET confirmed=0 WHERE id=3",[]).unwrap();
        for id in 100..1300 {
            conn.execute("INSERT INTO faces(id,file_id,person_id) VALUES(?1,?1,1)",[id]).unwrap();
        }
        let before=assignments(&conn);
        let target_before=crate::t_person_groups::person(&conn,2).unwrap();
        let result=assign_group(&mut conn,1,"Person 1",2,"Ally").unwrap();
        assert_eq!(result.id,2);assert_eq!(result.name,target_before.name);assert_eq!(result.thumbnail,target_before.thumbnail);
        assert_eq!(conn.query_row("SELECT count(*) FROM faces WHERE person_id=2 AND confirmed=1",[],|r|r.get::<_,i64>(0)).unwrap(),1202);
        assert_eq!(conn.query_row("SELECT confirmed FROM faces WHERE id=3",[],|r|r.get::<_,bool>(0)).unwrap(),false);
        assert_eq!(conn.query_row("SELECT person_id FROM faces WHERE id=5",[],|r|r.get::<_,Option<i64>>(0)).unwrap(),None);
        let history=latest(&conn).unwrap().unwrap();assert!(history.can_undo);assert_eq!(history.face_count,1202);
        undo(&mut conn,history.id).unwrap();assert_eq!(assignments(&conn),before);
    }

    #[test]
    fn whole_group_assignment_rejects_stale_names_ignored_groups_and_self_assignment_atomically() {
        let mut conn=fixture();let before=assignments(&conn);
        for (from,name,to,target) in [(1,"Renamed",2,"Ally"),(1,"Person 1",2,"Renamed"),(1,"Person 1",1,"Person 1"),(99,"Missing",2,"Ally")] {
            assert!(assign_group(&mut conn,from,name,to,target).is_err());assert_eq!(assignments(&conn),before);
            assert!(latest(&conn).unwrap().is_none());
        }
        for ignored in [1,2] {
            conn.execute("UPDATE persons SET is_ignored=1 WHERE id=?1",[ignored]).unwrap();
            assert!(assign_group(&mut conn,1,"Person 1",2,"Ally").is_err());assert_eq!(assignments(&conn),before);
            conn.execute("UPDATE persons SET is_ignored=0 WHERE id=?1",[ignored]).unwrap();
        }
    }

    #[test]
    fn assignment_undo_preserves_later_reviews_of_the_destinations_other_faces() {
        let mut conn=fixture();
        conn.execute("UPDATE faces SET confirmed=0 WHERE id=3",[]).unwrap();
        assign_group(&mut conn,1,"Person 1",2,"Ally").unwrap();
        conn.execute("UPDATE faces SET confirmed=1,review_revision=review_revision+1 WHERE id=3",[]).unwrap();
        let history=latest(&conn).unwrap().unwrap();assert!(history.can_undo);
        undo(&mut conn,history.id).unwrap();
        assert!(conn.query_row("SELECT confirmed FROM faces WHERE id=3",[],|r|r.get::<_,bool>(0)).unwrap());
        assert_eq!(conn.query_row("SELECT person_id FROM faces WHERE id=1",[],|r|r.get::<_,i64>(0)).unwrap(),1);
    }
    #[test]
    fn consecutive_merges_can_be_undone_in_reverse_order_with_rejections_intact() {
        let mut conn = fixture();
        let before = assignments(&conn);
        conn.execute_batch("INSERT INTO face_rejections(face_id,person_id) VALUES(5,1),(6,2);")
            .unwrap();
        let before_rejected = rejected(&conn);
        merge(&mut conn, 1, 2, "Ally").unwrap();
        let first = latest(&conn).unwrap().unwrap().id;
        assert!(rejected(&conn).contains(&(5, 2)));
        merge(&mut conn, 2, 3, "Gary").unwrap();
        let second = latest(&conn).unwrap().unwrap().id;
        assert!(undo(&mut conn, first).is_err());
        undo(&mut conn, second).unwrap();
        assert!(latest(&conn).unwrap().unwrap().can_undo);
        undo(&mut conn, first).unwrap();
        assert_eq!(assignments(&conn), before);
        assert_eq!(rejected(&conn), before_rejected);
    }

    #[test]
    fn saved_person_filters_follow_merge_chains_and_return_after_undo() {
        let mut conn = fixture();
        let files = |conn: &Connection| -> Vec<i64> {
            conn.prepare("WITH RECURSIVE linked(id) AS (SELECT 1 UNION SELECT m.target_id FROM person_merge_aliases m JOIN linked l ON m.source_id=l.id)
                SELECT DISTINCT file_id FROM faces WHERE person_id IN (SELECT id FROM linked) ORDER BY file_id").unwrap()
                .query_map([],|r|r.get(0)).unwrap().collect::<Result<_,_>>().unwrap()
        };
        assert_eq!(files(&conn), vec![10, 11]);
        merge(&mut conn, 1, 2, "Ally").unwrap();
        let first = latest(&conn).unwrap().unwrap().id;
        assert_eq!(files(&conn), vec![10, 11, 12]);
        merge(&mut conn, 2, 3, "Gary").unwrap();
        let second = latest(&conn).unwrap().unwrap().id;
        assert_eq!(files(&conn), vec![10, 11, 12, 13]);
        undo(&mut conn, second).unwrap();
        assert_eq!(files(&conn), vec![10, 11, 12]);
        undo(&mut conn, first).unwrap();
        assert_eq!(files(&conn), vec![10, 11]);
    }
    #[test]
    fn later_manual_face_corrections_are_never_overwritten_by_undo() {
        let mut conn = fixture();
        merge(&mut conn, 1, 2, "Ally").unwrap();
        let id = latest(&conn).unwrap().unwrap().id;
        conn.execute(
            "UPDATE faces SET last_merge_id=NULL,review_revision=review_revision+1 WHERE id=1",
            [],
        )
        .unwrap();
        let current = assignments(&conn);
        assert!(!latest(&conn).unwrap().unwrap().can_undo);
        assert!(undo(&mut conn, id).is_err());
        assert_eq!(assignments(&conn), current);
    }
    #[test]
    fn unrelated_new_confirmations_and_target_renames_survive_undo() {
        let mut conn = fixture();
        merge(&mut conn, 1, 2, "Ally").unwrap();
        let id = latest(&conn).unwrap().unwrap().id;
        conn.execute("UPDATE faces SET person_id=2,confirmed=1 WHERE id=5", [])
            .unwrap();
        conn.execute("UPDATE persons SET name='Ally renamed' WHERE id=2", [])
            .unwrap();
        undo(&mut conn, id).unwrap();
        assert_eq!(
            conn.query_row("SELECT person_id FROM faces WHERE id=5", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            2
        );
        assert_eq!(
            crate::t_person_groups::person(&conn, 2)
                .unwrap()
                .name
                .as_deref(),
            Some("Ally renamed")
        );
    }
    #[test]
    fn undo_history_survives_restart_and_ordinary_reindexing() {
        let mut conn = fixture();
        merge(&mut conn, 1, 2, "Ally").unwrap();
        crate::t_person_groups::save_clusters(
            &mut conn,
            &[(Some(2), vec![1, 2, 3]), (Some(3), vec![4])],
        )
        .unwrap();
        let path =
            std::env::temp_dir().join(format!("lap-merge-history-{}.db", uuid::Uuid::new_v4()));
        conn.execute("VACUUM INTO ?1", [path.to_string_lossy().as_ref()])
            .unwrap();
        drop(conn);
        let mut reopened = Connection::open(&path).unwrap();
        reopened.execute_batch("PRAGMA foreign_keys=ON").unwrap();
        let history = latest(&reopened).unwrap().unwrap();
        assert!(history.can_undo);
        undo(&mut reopened, history.id).unwrap();
        assert_eq!(
            crate::t_person_groups::person(&reopened, 1).unwrap().count,
            Some(2)
        );
        drop(reopened);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn a_failed_undo_rolls_back_history_and_group_changes() {
        let mut conn = fixture();
        merge(&mut conn, 1, 2, "Ally").unwrap();
        let id = latest(&conn).unwrap().unwrap().id;
        conn.execute_batch("CREATE TRIGGER fail_restore BEFORE INSERT ON persons WHEN NEW.id=1 BEGIN SELECT RAISE(ABORT,'test'); END;").unwrap();
        assert!(undo(&mut conn, id).is_err());
        assert!(latest(&conn).unwrap().unwrap().can_undo);
        conn.execute_batch("DROP TRIGGER fail_restore;").unwrap();
        undo(&mut conn, id).unwrap();
    }
}

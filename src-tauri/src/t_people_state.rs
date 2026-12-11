//! User visibility decisions are separate from names, matching confidence and model output.
use rusqlite::{params, Connection, OptionalExtension};

pub fn person_filter(filter: &str) -> Result<&'static str, String> {
    match filter {
        "all" => Ok("p.is_ignored=0"),
        "named" => Ok("p.is_ignored=0 AND p.is_named=1"),
        "unknown" => Ok("p.is_ignored=0 AND p.is_named=0"),
        "ignored" => Ok("p.is_ignored=1"),
        "needs_review" => Ok("p.is_ignored=0 AND EXISTS(SELECT 1 FROM faces review_face WHERE review_face.person_id=p.id AND review_face.confirmed=0 AND review_face.is_not_face=0)"),
        _ => Err("Unknown People filter.".into()),
    }
}

// Only used to interpret legacy names during migration and old merge-history restoration.
pub fn legacy_named(name: Option<&str>, manual: bool) -> bool {
    let name = name.unwrap_or("").trim();
    manual && !name.is_empty() && !name.strip_prefix("Person ")
        .is_some_and(|suffix| !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit()))
}

pub fn set_ignored(conn: &mut Connection, id: i64, expected_name: &str,
    expected_ignored: bool, ignored: bool) -> Result<Vec<i64>, String> {
    let tx = conn.transaction().map_err(|e|e.to_string())?;
    let state: Option<(Option<String>,bool)> = tx.query_row(
        "SELECT name,is_ignored FROM persons WHERE id=?1",[id],|r|Ok((r.get(0)?,r.get(1)?)))
        .optional().map_err(|e|e.to_string())?;
    let (name, old) = state.ok_or("This person group no longer exists. Refresh People.")?;
    if name.as_deref().unwrap_or("") != expected_name || old != expected_ignored {
        return Err("This person changed. Refresh People and try again.".into());
    }
    let files = {
        let mut stmt=tx.prepare("SELECT DISTINCT file_id FROM faces WHERE person_id=?1").map_err(|e|e.to_string())?;
        let rows=stmt.query_map([id],|r|r.get(0)).map_err(|e|e.to_string())?
            .collect::<Result<Vec<i64>,_>>().map_err(|e|e.to_string())?;
        rows
    };
    // Keep the identity through subsequent clustering, without changing which faces were confirmed.
    tx.execute("UPDATE persons SET is_ignored=?1,is_manual=1 WHERE id=?2",params![ignored,id])
        .map_err(|e|e.to_string())?;
    tx.commit().map_err(|e|e.to_string())?;
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture()->Connection {
        let conn=Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;
            CREATE TABLE persons(id INTEGER PRIMARY KEY AUTOINCREMENT,name TEXT,thumbnail BLOB,cover_face_id INTEGER,created_at INTEGER,is_manual INTEGER NOT NULL DEFAULT 0);
            CREATE TABLE afiles(id INTEGER PRIMARY KEY,name TEXT,has_faces INTEGER DEFAULT 1);
            CREATE TABLE faces(id INTEGER PRIMARY KEY,file_id INTEGER REFERENCES afiles(id),person_id INTEGER REFERENCES persons(id) ON DELETE SET NULL,embedding BLOB,bbox TEXT);
            INSERT INTO persons(id,name,is_manual) VALUES(1,'Ally',1),(2,'Person 2',0),(3,'Person 3',1);
            INSERT INTO afiles(id,name) VALUES(1,'a.jpg'),(2,'b.jpg'),(3,'c.jpg');").unwrap();
        crate::t_migration::migrate_face_review(&conn).unwrap();
        crate::t_migration::migrate_people_state(&conn).unwrap();
        conn.execute_batch("INSERT INTO faces(id,file_id,person_id,confirmed,bbox) VALUES(1,1,1,1,'{}'),(2,2,2,0,'{}'),(3,3,3,1,'{}');").unwrap();
        conn
    }
    #[test]
    fn migration_keeps_confirmed_generated_groups_unknown_and_is_idempotent() {
        let conn=fixture();
        let flags=||conn.prepare("SELECT id,is_named,is_ignored FROM persons ORDER BY id").unwrap()
            .query_map([],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,bool>(1)?,r.get::<_,bool>(2)?))).unwrap()
            .collect::<Result<Vec<_>,_>>().unwrap();
        assert_eq!(flags(),vec![(1,true,false),(2,false,false),(3,false,false)]);
        crate::t_migration::migrate_people_state(&conn).unwrap();
        assert_eq!(flags(),vec![(1,true,false),(2,false,false),(3,false,false)]);
    }
    #[test]
    fn ignore_and_restore_preserve_assignments_and_confirmation_and_survive_clustering() {
        let mut conn=fixture();
        assert_eq!(set_ignored(&mut conn,2,"Person 2",false,true).unwrap(),vec![2]);
        assert_eq!(crate::t_person_groups::manual_assignments(&conn).unwrap().get(&2),Some(&2));
        crate::t_person_groups::save_clusters(&mut conn,&[(Some(1),vec![1]),(Some(2),vec![2]),(Some(3),vec![3])]).unwrap();
        assert_eq!(conn.query_row("SELECT person_id,confirmed FROM faces WHERE id=2",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,bool>(1)?))).unwrap(),(2,false));
        set_ignored(&mut conn,2,"Person 2",true,false).unwrap();
        assert!(!crate::t_person_groups::person(&conn,2).unwrap().is_ignored);
        assert!(!crate::t_person_groups::person(&conn,2).unwrap().is_named);
    }
    #[test]
    fn filters_do_not_leak_ignored_people_and_explicit_generated_looking_names_are_named() {
        let mut conn=fixture();
        crate::t_person_groups::rename(&mut conn,2,"Person 99",true).unwrap();
        assert!(crate::t_person_groups::person(&conn,2).unwrap().is_named);
        set_ignored(&mut conn,2,"Person 99",false,true).unwrap();
        let ids=|filter|conn.prepare(&format!("SELECT id FROM persons p WHERE {} ORDER BY id",person_filter(filter).unwrap())).unwrap()
            .query_map([],|r|r.get::<_,i64>(0)).unwrap().collect::<Result<Vec<_>,_>>().unwrap();
        assert_eq!(ids("all"),vec![1,3]);assert_eq!(ids("named"),vec![1]);
        assert_eq!(ids("unknown"),vec![3]);assert_eq!(ids("ignored"),vec![2]);
        assert!(person_filter("injected SQL").is_err());
    }
    #[test]
    fn stale_ignore_requests_cannot_reverse_a_later_decision() {
        let mut conn=fixture();
        set_ignored(&mut conn,2,"Person 2",false,true).unwrap();
        assert!(set_ignored(&mut conn,2,"Person 2",false,false).is_err());
        assert!(set_ignored(&mut conn,2,"old name",true,false).is_err());
        assert!(crate::t_person_groups::person(&conn,2).unwrap().is_ignored);
    }
    #[test]
    fn not_a_face_is_reversible_after_clustering_without_losing_identity() {
        let mut conn=fixture();
        let edit=|action:&str,revision|crate::t_face_review::FaceEdit{face_id:2,expected_person_id:Some(2),revision,
            action:action.into(),person_id:None,new_name:None,expected_name:None};
        crate::t_face_review::edit(&mut conn,&[edit("not_face",0)]).unwrap();
        assert_eq!(crate::t_person_groups::person(&conn,2).unwrap().count,Some(0));
        assert!(!crate::t_person_groups::manual_assignments(&conn).unwrap().contains_key(&2));
        crate::t_person_groups::save_clusters(&mut conn,&[(Some(1),vec![1]),(Some(3),vec![3])]).unwrap();
        assert_eq!(conn.query_row("SELECT person_id,confirmed,is_not_face FROM faces WHERE id=2",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,bool>(1)?,r.get::<_,bool>(2)?))).unwrap(),(2,false,true));
        crate::t_face_review::edit(&mut conn,&[edit("restore_face",1)]).unwrap();
        assert_eq!(crate::t_person_groups::person(&conn,2).unwrap().count,Some(1));
        assert_eq!(conn.query_row("SELECT has_faces FROM afiles WHERE id=2",[],|r|r.get::<_,i64>(0)).unwrap(),1);
        assert!(crate::t_face_review::edit(&mut conn,&[edit("not_face",0)]).is_err());
    }

    #[test]
    fn future_matching_faces_join_the_ignored_identity_while_rejected_faces_remain_rejected() {
        let conn=fixture();
        let root=std::env::temp_dir().join(format!("lap-ignored-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let path=root.join("test.db");
        conn.execute("VACUUM INTO ?1",[path.to_string_lossy().as_ref()]).unwrap();
        let mut db=Connection::open(&path).unwrap();
        for (id,values) in [(1,[1.0_f32,0.0]),(2,[0.0,1.0]),(3,[-1.0,0.0])] {
            let bytes:Vec<_>=values.iter().flat_map(|n|n.to_le_bytes()).collect();
            db.execute("UPDATE faces SET embedding=?1 WHERE id=?2",params![bytes,id]).unwrap();
        }
        set_ignored(&mut db,2,"Person 2",false,true).unwrap();
        let bytes:Vec<_>=[0.0_f32,1.0].iter().flat_map(|n|n.to_le_bytes()).collect();
        db.execute("INSERT INTO faces(id,file_id,embedding,confirmed) VALUES(4,1,?1,0)",[bytes]).unwrap();
        let edit=crate::t_face_review::FaceEdit{face_id:3,expected_person_id:Some(3),revision:0,action:"not_face".into(),person_id:None,new_name:None,expected_name:None};
        crate::t_face_review::edit(&mut db,&[edit]).unwrap();
        struct Reset(std::path::PathBuf);
        impl Drop for Reset {fn drop(&mut self){crate::t_sqlite::TEST_DB_PATH.with(|p|p.replace(None));let _=std::fs::remove_dir_all(&self.0);}}
        let _reset=Reset(root);
        crate::t_sqlite::TEST_DB_PATH.with(|p|p.replace(Some(path.to_string_lossy().into_owned())));
        crate::t_cluster::cluster_faces(0.55,|_|{},||false).unwrap();
        assert_eq!(db.query_row("SELECT person_id FROM faces WHERE id=4",[],|r|r.get::<_,i64>(0)).unwrap(),2);
        assert_eq!(db.query_row("SELECT is_not_face FROM faces WHERE id=3",[],|r|r.get::<_,bool>(0)).unwrap(),true);
        drop(db);
    }
}

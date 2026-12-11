//! Display crops only: recognition embeddings and review decisions are untouched.
use image::DynamicImage;
use rusqlite::Connection;
use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

pub(crate) fn thumbnail(conn: &Connection, face: i64) -> Result<Option<Vec<u8>>, String> {
    let library = crate::t_config::current_library_id()?;
    thumbnail_with(
        conn,
        face,
        || {
            Ok(crate::t_cache_storage::root()?
                .join(&library)
                .join("face-previews"))
        },
        |file| {
            crate::t_sqlite::AThumb::fetch(file)
                .ok()
                .flatten()
                .and_then(|t| t.thumb_data)
                .and_then(|bytes| image::load_from_memory(&bytes).ok())
        },
    )
}

pub(crate) fn thumbnail_with(
    conn: &Connection,
    face: i64,
    cache_root: impl Fn() -> Result<PathBuf, String>,
    load_cached: impl FnOnce(i64) -> Option<DynamicImage>,
) -> Result<Option<Vec<u8>>, String> {
    let (file,bbox,width,height,orientation,name,folder,modified,thumb_key):(i64,String,Option<u32>,Option<u32>,i32,String,String,Option<i64>,Option<String>)=conn.query_row(
        "SELECT a.id,f.bbox,a.width,a.height,COALESCE(a.e_orientation,1),a.name,d.path,a.modified_at,t.thumb_key FROM faces f JOIN afiles a ON a.id=f.file_id JOIN afolders d ON d.id=a.folder_id LEFT JOIN athumbs t ON t.file_id=a.id WHERE f.id=?1",
        [face],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?,r.get(8)?))).map_err(|e|e.to_string())?;
    let path = Path::new(&folder).join(name);
    let local = crate::t_utils::content_readable(&path.to_string_lossy());
    let stamp = if local {
        fs::metadata(&path).ok().map(|m| {
            (
                m.len(),
                m.modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok()),
            )
        })
    } else {
        None
    };
    let key=blake3::hash(format!("face-display-v2|{file}|{}|{bbox}|{width:?}|{height:?}|{orientation}|{modified:?}|{thumb_key:?}|{local}|{stamp:?}",path.display()).as_bytes()).to_hex().to_string();
    let relative = PathBuf::from(face.to_string()).join(format!("{key}.jpg"));
    // Release the migration lock before calling AThumb, which acquires it itself.
    let cached = {
        let _access = crate::t_cache_storage::access()?;
        cache_root()
            .ok()
            .and_then(|root| fs::read(root.join(&relative)).ok())
    };
    if let Some(bytes) = cached.filter(|bytes| image::load_from_memory(bytes).is_ok()) {
        return Ok(Some(bytes));
    }
    let original = local
        .then(|| image::open(&path).ok())
        .flatten()
        .map(|image| crate::t_image::apply_orientation(image, orientation));
    let from_original = original.is_some();
    let Some(image) = original.or_else(|| load_cached(file)) else {
        return Ok(None);
    };
    let Some(crop) = crate::t_face_review::crop_in_frame(&image, &bbox, width, height, orientation)
    else {
        return Ok(None);
    };
    let mut bytes = Cursor::new(Vec::new());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 90)
        .encode_image(&crop)
        .map_err(|e| e.to_string())?;
    let bytes = bytes.into_inner();
    // A temporary original read failure must not pin a low-quality fallback.
    if from_original || !local {
        let _access = crate::t_cache_storage::access()?;
        if let Ok(root) = cache_root() {
            let dest = root.join(&relative);
            if let Some(parent) = dest.parent() {
                if fs::create_dir_all(parent).is_ok() {
                    let temp = parent.join(format!("{}.tmp", uuid::Uuid::new_v4()));
                    if fs::write(&temp, &bytes).is_ok() {
                        if fs::rename(&temp, &dest).is_err() {
                            let _ = fs::remove_file(&temp);
                        } else if let Ok(entries) = fs::read_dir(parent) {
                            for old in entries
                                .flatten()
                                .map(|e| e.path())
                                .filter(|p| p != &dest && p.extension().is_some_and(|e| e == "jpg"))
                            {
                                let _ = fs::remove_file(old);
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(Some(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture {
        root: PathBuf,
        conn: Connection,
    }
    impl Fixture {
        fn new() -> Self {
            let root =
                std::env::temp_dir().join(format!("lap-face-preview-{}", uuid::Uuid::new_v4()));
            fs::create_dir_all(&root).unwrap();
            let conn = Connection::open_in_memory().unwrap();
            conn.execute_batch("CREATE TABLE faces(id INTEGER PRIMARY KEY,file_id INTEGER,bbox TEXT);CREATE TABLE afiles(id INTEGER PRIMARY KEY,folder_id INTEGER,name TEXT,width INTEGER,height INTEGER,e_orientation INTEGER,modified_at INTEGER);CREATE TABLE afolders(id INTEGER PRIMARY KEY,path TEXT);CREATE TABLE athumbs(file_id INTEGER PRIMARY KEY,thumb_key TEXT);
                INSERT INTO afiles VALUES(1,1,'photo.png',600,400,1,100);INSERT INTO athumbs VALUES(1,'preview-key');
                INSERT INTO faces VALUES(1,1,'{\"x\":200,\"y\":100,\"width\":100,\"height\":80}');").unwrap();
            conn.execute(
                "INSERT INTO afolders VALUES(1,?1)",
                [root.to_string_lossy().as_ref()],
            )
            .unwrap();
            Self { root, conn }
        }
        fn write_original(&self) {
            image::RgbImage::from_fn(600, 400, |x, y| {
                image::Rgb([(x % 255) as u8, (y % 255) as u8, 0])
            })
            .save(self.root.join("photo.png"))
            .unwrap();
        }
        fn preview(&self, fallback: impl FnOnce(i64) -> Option<DynamicImage>) -> Vec<u8> {
            thumbnail_with(&self.conn, 1, || Ok(self.root.join("cache")), fallback)
                .unwrap()
                .unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
    #[test]
    #[ignore = "requires a consistent snapshot and readable local photos via LAP_THUMBNAIL_BENCHMARK_DB"]
    fn benchmark_local_face_preview_cache() {
        let source = std::env::var("LAP_THUMBNAIL_BENCHMARK_DB").expect("Snapshot required");
        let conn = Connection::open_with_flags(source, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
        let cache =
            std::env::temp_dir().join(format!("lap-preview-benchmark-{}", uuid::Uuid::new_v4()));
        let ids: Vec<i64> = conn
            .prepare("SELECT id FROM faces WHERE is_not_face=0 LIMIT 200")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let mut checked = false;
        for id in ids {
            let start = std::time::Instant::now();
            if let Some(first) = thumbnail_with(&conn, id, || Ok(cache.clone()), |_| None).unwrap()
            {
                let cold = start.elapsed();
                let start = std::time::Instant::now();
                let second = thumbnail_with(
                    &conn,
                    id,
                    || Ok(cache.clone()),
                    |_| panic!("Cache should be reusable"),
                )
                .unwrap()
                .unwrap();
                assert_eq!(first, second);
                let image = image::load_from_memory(&first).unwrap();
                println!(
                    "Local original crop {}x{}: first {:?}, cached {:?}",
                    image.width(),
                    image.height(),
                    cold,
                    start.elapsed()
                );
                checked = true;
                break;
            }
        }
        assert!(checked, "At least one readable local photo is needed");
        let _ = fs::remove_dir_all(cache);
    }
    #[test]
    fn original_face_pixels_are_preferred_and_cached_without_altering_face_rows() {
        let f = Fixture::new();
        f.write_original();
        let bytes =
            f.preview(|_| panic!("A readable original must be used before the small preview"));
        let image = image::load_from_memory(&bytes).unwrap();
        assert!(image.width() > 100);
        assert!(image.height() > 80);
        // Keep size and mtime unchanged while making the original undecodable:
        // a cache hit must still work without reopening/decoding the image.
        let path = f.root.join("photo.png");
        let meta = fs::metadata(&path).unwrap();
        let time = meta.modified().unwrap();
        fs::write(&path, vec![0; meta.len() as usize]).unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(time)
            .unwrap();
        assert_eq!(
            f.preview(|_| panic!("The existing crop must be reused")),
            bytes
        );
        assert_eq!(
            f.conn
                .query_row("SELECT bbox FROM faces WHERE id=1", [], |r| r
                    .get::<_, String>(0))
                .unwrap(),
            "{\"x\":200,\"y\":100,\"width\":100,\"height\":80}"
        );
    }
    #[test]
    fn cached_preview_is_a_fallback_and_a_new_local_original_upgrades_it() {
        let f = Fixture::new();
        let small = f.preview(|_| Some(DynamicImage::new_rgb8(30, 20)));
        assert!(image::load_from_memory(&small).unwrap().width() < 20);
        assert_eq!(
            f.preview(|_| panic!("Offline crop should be cached")),
            small
        );
        f.write_original();
        let sharp = f.preview(|_| panic!("Use the newly available original"));
        assert!(image::load_from_memory(&sharp).unwrap().width() > 100);
        assert_eq!(fs::read_dir(f.root.join("cache/1")).unwrap().count(), 1);
    }
    #[test]
    fn changed_bounds_invalidate_the_crop_and_unavailable_cache_does_not_block_review() {
        let f = Fixture::new();
        f.write_original();
        let before = f.preview(|_| None);
        f.conn
            .execute(
                "UPDATE faces SET bbox='{\"x\":10,\"y\":20,\"width\":100,\"height\":80}'",
                [],
            )
            .unwrap();
        let after = f.preview(|_| None);
        assert_ne!(before, after);
        assert_eq!(fs::read_dir(f.root.join("cache/1")).unwrap().count(), 1);
        assert!(
            thumbnail_with(&f.conn, 1, || Err("Cache offline".into()), |_| None)
                .unwrap()
                .is_some()
        );
    }
}

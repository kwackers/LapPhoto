//! Face review uses the existing embeddings. Human decisions never run or change a model.
use crate::t_cluster::parse_embedding;
use crate::t_sqlite::Person;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Serialize)]
pub struct ReviewFace {
    pub id: i64,
    pub file_id: i64,
    pub file_name: String,
    pub person_id: Option<i64>,
    pub person_name: Option<String>,
    pub confirmed: bool,
    pub revision: i64,
    pub similarity: Option<f32>,
    pub is_not_face: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewRequest {
    pub person_id: Option<i64>,
    pub file_id: Option<i64>,
    pub suggestions: bool,
    pub offset: usize,
    pub limit: usize,
    pub max_distance: Option<f32>,
    #[serde(default)]
    pub not_faces: bool,
    #[serde(default)]
    pub show_confirmed: bool,
}
#[derive(Serialize)]
pub struct ReviewPage {
    pub faces: Vec<ReviewFace>,
    pub total: usize,
    pub has_more: bool,
}
struct Candidate {
    face: ReviewFace,
    embedding: Option<Vec<f32>>,
}

fn candidates(conn: &Connection) -> Result<Vec<Candidate>, String> {
    let mut stmt = conn.prepare("SELECT f.id,f.file_id,a.name,f.person_id,p.name,f.confirmed,f.review_revision,f.embedding,f.is_not_face
        FROM faces f JOIN afiles a ON a.id=f.file_id LEFT JOIN persons p ON p.id=f.person_id ORDER BY f.id")
        .map_err(|e| e.to_string())?;
    let result = stmt
        .query_map([], |r| {
            let bytes: Option<Vec<u8>> = r.get(7)?;
            Ok(Candidate {
                face: ReviewFace {
                    id: r.get(0)?,
                    file_id: r.get(1)?,
                    file_name: r.get(2)?,
                    person_id: r.get(3)?,
                    person_name: r.get(4)?,
                    confirmed: r.get(5)?,
                    revision: r.get(6)?,
                    similarity: None,
                    is_not_face: r.get(8)?,
                },
                embedding: bytes.as_deref().and_then(parse_embedding),
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string());
    result
}

/// Mean of the best three reference similarities; this is a ranking score, not a probability.
fn resemblance(reference: &[&[f32]], embedding: &[f32]) -> Option<f32> {
    let mut scores: Vec<f32> = reference
        .iter()
        .filter(|r| r.len() == embedding.len())
        .map(|r| {
            r.iter()
                .zip(embedding)
                .map(|(a, b)| a * b)
                .sum::<f32>()
                .clamp(-1., 1.)
        })
        .filter(|score| score.is_finite())
        .collect();
    scores.sort_by(|a, b| b.total_cmp(a));
    let count = scores.len().min(3);
    (count > 0).then(|| scores[..count].iter().sum::<f32>() / count as f32)
}

pub fn page(conn: &Connection, request: &ReviewRequest) -> Result<ReviewPage, String> {
    if request.not_faces && request.suggestions { return Err("Rejected regions cannot be match suggestions.".into()); }
    if request.suggestions && request.person_id.is_none() {
        return Err("Choose a person to review suggestions for.".into());
    }
    let mut rows = candidates(conn)?;
    rows.retain(|r|r.face.is_not_face==request.not_faces);
    if request.suggestions {
        let person = request.person_id.unwrap();
        let ignored:bool=conn.query_row("SELECT is_ignored FROM persons WHERE id=?1",[person],|r|r.get(0)).optional().map_err(|e|e.to_string())?.unwrap_or(false);
        if ignored { return Err("Restore this ignored person before reviewing suggestions.".into()); }
        if !conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM persons WHERE id=?1)",
                [person],
                |r| r.get::<_, bool>(0),
            )
            .map_err(|e| e.to_string())?
        {
            return Err("This person group no longer exists.".into());
        }
        let has_confirmed = rows
            .iter()
            .any(|r| r.face.person_id == Some(person) && r.face.confirmed);
        let refs: Vec<_> = rows
            .iter()
            .filter(|r| r.face.person_id == Some(person) && (!has_confirmed || r.face.confirmed))
            .filter_map(|r| r.embedding.as_deref())
            .collect();
        let refs: Vec<_> = refs
            .iter()
            .step_by(refs.len().div_ceil(64).max(1))
            .copied()
            .collect();
        let occupied: HashSet<_> = rows
            .iter()
            .filter(|r| r.face.person_id == Some(person) && r.face.confirmed)
            .map(|r| r.face.file_id)
            .collect();
        let rejected: HashSet<i64> = {
            let mut stmt = conn
                .prepare("SELECT face_id FROM face_rejections WHERE person_id=?1")
                .map_err(|e| e.to_string())?;
            let ids = stmt
                .query_map([person], |r| r.get(0))
                .map_err(|e| e.to_string())?
                .collect::<Result<_, _>>()
                .map_err(|e| e.to_string())?;
            ids
        };
        let cutoff = request.max_distance.unwrap_or(0.65);
        if !cutoff.is_finite() || !(0.1..=0.9).contains(&cutoff) {
            return Err("Invalid suggestion distance.".into());
        }
        let ignored_faces: HashSet<i64>={
            let mut stmt=conn.prepare("SELECT f.id FROM faces f JOIN persons p ON p.id=f.person_id WHERE p.is_ignored=1").map_err(|e|e.to_string())?;
            let ids=stmt.query_map([],|r|r.get(0)).map_err(|e|e.to_string())?.collect::<Result<_,_>>().map_err(|e|e.to_string())?; ids
        };
        let ranked: Vec<_> = rows
            .iter()
            .filter(|r| {
                !r.face.confirmed
                    && !ignored_faces.contains(&r.face.id)
                    && !rejected.contains(&r.face.id)
                    && !occupied.contains(&r.face.file_id)
            })
            .filter(|r| has_confirmed || r.face.person_id != Some(person))
            .filter_map(|r| {
                r.embedding
                    .as_deref()
                    .and_then(|emb| resemblance(&refs, emb))
                    .filter(|score| 1. - score <= cutoff)
                    .map(|score| {
                        let mut face = r.face.clone();
                        face.similarity = Some(score);
                        face
                    })
            })
            .collect();
        rows = ranked
            .into_iter()
            .map(|face| Candidate {
                face,
                embedding: None,
            })
            .collect();
        rows.sort_by(|a, b| {
            b.face
                .similarity
                .unwrap()
                .total_cmp(&a.face.similarity.unwrap())
                .then(a.face.id.cmp(&b.face.id))
        });
        let mut files = HashSet::new();
        rows.retain(|r| files.insert(r.face.file_id));
    } else {
        rows.retain(|r| match (request.person_id, request.file_id) {
            (_, Some(file)) => r.face.file_id == file,
            (Some(person), None) => r.face.person_id == Some(person),
            (None, None) => request.not_faces || r.face.person_id.is_none(),
        });
        if !request.not_faces && !request.show_confirmed {
            rows.retain(|r| !r.face.confirmed);
        }
    }
    let total = rows.len();
    let limit = request.limit.clamp(1, 60);
    let faces = rows
        .into_iter()
        .skip(request.offset)
        .take(limit)
        .map(|r| r.face)
        .collect();
    Ok(ReviewPage {
        faces,
        total,
        has_more: request.offset.saturating_add(limit) < total,
    })
}

pub fn targets(conn: &Connection, search: &str) -> Result<Vec<Person>, String> {
    let key = search.trim().to_lowercase();
    let id = key.strip_prefix('#').and_then(|id| id.parse::<i64>().ok());
    let mut stmt=conn.prepare("SELECT p.id,p.name,COUNT(DISTINCT f.file_id),p.thumbnail,p.is_named,p.is_ignored
        FROM persons p LEFT JOIN faces f ON f.person_id=p.id AND f.is_not_face=0 WHERE p.is_ignored=0 GROUP BY p.id
        HAVING p.is_manual=1 OR COUNT(f.id)>0 ORDER BY p.is_manual DESC,COUNT(DISTINCT f.file_id) DESC,p.id")
        .map_err(|e|e.to_string())?;
    use base64::Engine;
    let rows = stmt
        .query_map([], |r| {
            let thumb: Option<Vec<u8>> = r.get(3)?;
            Ok(Person {
                id: r.get(0)?,
                name: r.get(1)?,
                count: r.get(2)?,
                thumbnail: thumb.map(|b| base64::engine::general_purpose::STANDARD.encode(b)),
                is_named: r.get(4)?,
                is_ignored: r.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .filter(|p| {
            key.is_empty()
                || Some(p.id) == id
                || p.name
                    .as_deref()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(&key)
        })
        .take(100)
        .collect())
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceEdit {
    pub face_id: i64,
    pub expected_person_id: Option<i64>,
    pub revision: i64,
    pub action: String,
    pub person_id: Option<i64>,
    pub new_name: Option<String>,
    pub expected_name: Option<String>,
}

fn target(conn: &Connection, edit: &FaceEdit) -> Result<i64, String> {
    if let Some(id) = edit.person_id {
        if conn.query_row("SELECT is_ignored FROM persons WHERE id=?1",[id],|r|r.get::<_,bool>(0)).optional().map_err(|e|e.to_string())?.unwrap_or(false) {
            return Err("Restore this ignored person before assigning faces.".into());
        }
        let name = conn
            .query_row("SELECT name FROM persons WHERE id=?1", [id], |r| {
                r.get::<_, Option<String>>(0)
            })
            .optional()
            .map_err(|e| e.to_string())?
            .ok_or("The selected person no longer exists.")?;
        if let Some(expected) = &edit.expected_name {
            if name.as_deref().unwrap_or("") != expected {
                return Err("The selected person's name changed. Please choose them again.".into());
            }
        }
        return Ok(id);
    }
    let name = edit.new_name.as_deref().unwrap_or("").trim();
    if name.is_empty() || name.chars().count() > 255 || name.chars().any(char::is_control) {
        return Err("Enter a valid person name (1–255 characters).".into());
    }
    let mut stmt = conn
        .prepare("SELECT name FROM persons")
        .map_err(|e| e.to_string())?;
    let names = stmt
        .query_map([], |r| r.get::<_, Option<String>>(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    if names
        .iter()
        .any(|n| n.as_deref().unwrap_or("").trim().to_lowercase() == name.to_lowercase())
    {
        return Err("A person with that name already exists. Choose the existing person.".into());
    }
    conn.execute(
        "INSERT INTO persons(name,is_manual,is_named,created_at) VALUES(?1,1,1,strftime('%s','now'))",
        [name],
    )
    .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

pub fn edit(conn: &mut Connection, edits: &[FaceEdit]) -> Result<Vec<i64>, String> {
    if edits.is_empty() || edits.len() > 1000 {
        return Err("Choose between 1 and 1,000 faces.".into());
    }
    let mut ids = HashSet::new();
    if edits.iter().any(|e| !ids.insert(e.face_id)) {
        return Err("A face was selected twice.".into());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let mut files = HashSet::new();
    // Several staged corrections can name the same new person. Reuse only
    // people created in this transaction; existing names still require an ID.
    let mut created_people = HashMap::<String, i64>::new();
    for edit in edits {
        let (file, old, revision): (i64, Option<i64>, i64) = tx
            .query_row(
                "SELECT file_id,person_id,review_revision FROM faces WHERE id=?1",
                [edit.face_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?
            .ok_or("This face no longer exists. Refresh the review.")?;
        if old != edit.expected_person_id || revision != edit.revision {
            return Err(
                "This face changed since the review was opened. Refresh and try again.".into(),
            );
        }
        let not_face:bool=tx.query_row("SELECT is_not_face FROM faces WHERE id=?1",[edit.face_id],|r|r.get(0)).map_err(|e|e.to_string())?;
        if not_face && edit.action != "restore_face" { return Err("Restore this rejected region before correcting its identity.".into()); }
        let assigned = match edit.action.as_str() {
            "not_face" | "restore_face" => {
                if edit.action=="restore_face" && !not_face { return Err("This region is already restored. Refresh the review.".into()); }
                tx.execute("UPDATE faces SET is_not_face=?1 WHERE id=?2",params![edit.action=="not_face",edit.face_id]).map_err(|e|e.to_string())?;
                if let Some(person)=old {
                    tx.execute("UPDATE persons SET is_manual=1 WHERE id=?1",[person]).map_err(|e|e.to_string())?;
                }
                old
            }
            "assign" | "confirm" => {
                let new_key = edit.new_name.as_deref().unwrap_or("").trim().to_lowercase();
                let id = if edit.person_id.is_none() {
                    if let Some(id) = created_people.get(&new_key) { *id }
                    else {
                        let id = target(&tx, edit)?;
                        created_people.insert(new_key, id);
                        id
                    }
                } else { target(&tx, edit)? };
                tx.execute("UPDATE persons SET is_manual=1 WHERE id=?1", [id])
                    .map_err(|e| e.to_string())?;
                tx.execute(
                    "DELETE FROM face_rejections WHERE face_id=?1 AND person_id=?2",
                    params![edit.face_id, id],
                )
                .map_err(|e| e.to_string())?;
                tx.execute(
                    "UPDATE faces SET person_id=?1,confirmed=1 WHERE id=?2",
                    params![id, edit.face_id],
                )
                .map_err(|e| e.to_string())?;
                Some(id)
            }
            "reject" => {
                let id = target(&tx, edit)?;
                tx.execute("UPDATE persons SET is_manual=1 WHERE id=?1", [id])
                    .map_err(|e| e.to_string())?;
                tx.execute("INSERT INTO face_rejections(face_id,person_id) VALUES(?1,?2) ON CONFLICT(face_id,person_id) DO UPDATE SET last_merge_id=NULL",params![edit.face_id,id]).map_err(|e|e.to_string())?;
                if old == Some(id) {
                    tx.execute(
                        "UPDATE faces SET person_id=NULL,confirmed=0 WHERE id=?1",
                        [edit.face_id],
                    )
                    .map_err(|e| e.to_string())?;
                    None
                } else {
                    old
                }
            }
            "unassign" => {
                tx.execute(
                    "UPDATE faces SET person_id=NULL,confirmed=1 WHERE id=?1",
                    [edit.face_id],
                )
                .map_err(|e| e.to_string())?;
                None
            }
            _ => return Err("Unknown face correction.".into()),
        };
        tx.execute(
            "UPDATE faces SET review_revision=review_revision+1,last_merge_id=NULL WHERE id=?1",
            [edit.face_id],
        )
        .map_err(|e| e.to_string())?;
        for person in [old, assigned].into_iter().flatten() {
            tx.execute("UPDATE persons SET thumbnail=NULL,cover_face_id=CASE WHEN cover_face_id=?1 AND ?2 IS NOT id THEN NULL ELSE cover_face_id END WHERE id=?3",params![edit.face_id,assigned,person]).map_err(|e|e.to_string())?;
        }
        files.insert(file);
    }
    for file in &files {
        tx.execute("UPDATE afiles SET has_faces=CASE WHEN EXISTS(SELECT 1 FROM faces WHERE file_id=?1 AND is_not_face=0) THEN 1 ELSE 2 END WHERE id=?1",[file]).map_err(|e|e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(files.into_iter().collect())
}

pub fn rejections(conn: &Connection) -> Result<HashMap<i64, HashSet<i64>>, String> {
    let mut stmt = conn
        .prepare("SELECT face_id,person_id FROM face_rejections")
        .map_err(|e| e.to_string())?;
    let mut result: HashMap<i64, HashSet<i64>> = HashMap::new();
    for row in stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
        .map_err(|e| e.to_string())?
    {
        let (face, person) = row.map_err(|e| e.to_string())?;
        result.entry(face).or_default().insert(person);
    }
    Ok(result)
}

/// A face rectangle normalised to the oriented photo, shared by crops and highlighting.
#[derive(Clone, Debug, Serialize)]
pub struct FaceRegion {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Serialize)]
pub struct FacePhotoContext {
    pub face_id: i64,
    pub file: crate::t_sqlite::AFile,
    pub region: Option<FaceRegion>,
}

pub fn photo_context(conn: &Connection, face_id: i64) -> Result<FacePhotoContext, String> {
    let (file_id, bbox): (i64, String) = conn
        .query_row(
            "SELECT file_id,bbox FROM faces WHERE id=?1",
            [face_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("This face no longer exists. Refresh the review.")?;
    let file = crate::t_sqlite::AFile::get_file_info(file_id)?
        .ok_or("This photo is no longer in the library.")?;
    let region = normalised_region(
        &bbox,
        file.width.and_then(|v| u32::try_from(v).ok()),
        file.height.and_then(|v| u32::try_from(v).ok()),
        file.e_orientation.unwrap_or(1) as i32,
    );
    Ok(FacePhotoContext {
        face_id,
        file,
        region,
    })
}

/// Crops only the cached image used by detection; opening review never downloads originals.
pub fn thumbnail(conn: &Connection, face: i64) -> Result<Option<String>, String> {
    let (file, bbox, width, height, orientation): (i64, String, Option<u32>, Option<u32>, i32) = conn
        .query_row("SELECT f.file_id,f.bbox,a.width,a.height,COALESCE(a.e_orientation,1) FROM faces f JOIN afiles a ON a.id=f.file_id WHERE f.id=?1", [face], |r| {
            Ok((r.get(0)?, r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))
        })
        .map_err(|e| e.to_string())?;
    let Some(data) = crate::t_sqlite::AThumb::fetch(file)?.and_then(|t| t.thumb_data) else {
        return Ok(None);
    };
    let image = image::load_from_memory(&data).map_err(|e| e.to_string())?;
    let Some(crop) = crop_in_frame(&image, &bbox, width, height, orientation) else {
        return Ok(None);
    };
    let mut bytes = std::io::Cursor::new(Vec::new());
    crop.write_to(&mut bytes, image::ImageFormat::Jpeg)
        .map_err(|e| e.to_string())?;
    use base64::Engine;
    Ok(Some(
        base64::engine::general_purpose::STANDARD.encode(bytes.into_inner()),
    ))
}
#[cfg(test)]
fn crop(image: &image::DynamicImage, bbox: &str) -> Option<image::DynamicImage> {
    crop_in_frame(image, bbox, None, None, 1)
}
fn crop_in_frame(
    image: &image::DynamicImage,
    bbox: &str,
    width: Option<u32>,
    height: Option<u32>,
    orientation: i32,
) -> Option<image::DynamicImage> {
    let b = normalised_region(
        bbox,
        width.or(Some(image.width())),
        height.or(Some(image.height())),
        orientation,
    )?;
    let face_x = b.x * image.width() as f32;
    let face_y = b.y * image.height() as f32;
    let face_w = b.width * image.width() as f32;
    let face_h = b.height * image.height() as f32;
    let x = (face_x - face_w * 0.2).max(0.) as u32;
    let y = (face_y - face_h * 0.2).max(0.) as u32;
    let w = (face_w * 1.4).max(1.) as u32;
    let h = (face_h * 1.4).max(1.) as u32;
    if x >= image.width() || y >= image.height() {
        return None;
    }
    Some(
        image
            .crop_imm(x, y, w.min(image.width() - x), h.min(image.height() - y))
            .resize(180, 180, image::imageops::FilterType::Triangle)
            .to_rgb8()
            .into(),
    )
}

// Shared by face crops and photo highlighting: both must use the same oriented frame.
fn normalised_region(
    bbox: &str,
    width: Option<u32>,
    height: Option<u32>,
    orientation: i32,
) -> Option<FaceRegion> {
    #[derive(Deserialize)]
    struct Bounds {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        reference_width: Option<u32>,
        reference_height: Option<u32>,
        coordinate_space: Option<String>,
    }
    let mut b: Bounds = serde_json::from_str(bbox).ok()?;
    if ![b.x, b.y, b.width, b.height].iter().all(|v| v.is_finite())
        || b.width <= 0.
        || b.height <= 0.
    {
        return None;
    }
    let mut reference_width = b.reference_width.or(width)?;
    let mut reference_height = b.reference_height.or(height)?;
    if reference_width == 0 || reference_height == 0 {
        return None;
    }
    // Existing index rows scale preview coordinates to the metadata width/height.
    // Original-image fallback detections instead need EXIF rotation into the preview.
    if b.coordinate_space.as_deref() == Some("original") {
        let (x, y, w, h) = (b.x, b.y, b.width, b.height);
        match orientation {
            2 => {
                b.x = reference_width as f32 - x - w;
            }
            4 => {
                b.y = reference_height as f32 - y - h;
            }
            5 => {
                b.x = y;
                b.y = x;
                b.width = h;
                b.height = w;
                std::mem::swap(&mut reference_width, &mut reference_height);
            }
            6 => {
                b.x = reference_height as f32 - y - h;
                b.y = x;
                b.width = h;
                b.height = w;
                std::mem::swap(&mut reference_width, &mut reference_height);
            }
            7 => {
                b.x = reference_height as f32 - y - h;
                b.y = reference_width as f32 - x - w;
                b.width = h;
                b.height = w;
                std::mem::swap(&mut reference_width, &mut reference_height);
            }
            8 => {
                b.x = y;
                b.y = reference_width as f32 - x - w;
                b.width = h;
                b.height = w;
                std::mem::swap(&mut reference_width, &mut reference_height);
            }
            3 => {
                b.x = reference_width as f32 - x - w;
                b.y = reference_height as f32 - y - h;
            }
            _ => {}
        }
    }
    let x = (b.x / reference_width as f32).clamp(0., 1.);
    let y = (b.y / reference_height as f32).clamp(0., 1.);
    let right = ((b.x + b.width) / reference_width as f32).clamp(0., 1.);
    let bottom = ((b.y + b.height) / reference_height as f32).clamp(0., 1.);
    (right > x && bottom > y).then_some(FaceRegion {
        x,
        y,
        width: right - x,
        height: bottom - y,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn photo_highlights_use_the_oriented_frame_for_all_exif_transforms() {
        let expected = [
            (1, [0.1, 0.1, 0.3, 0.2]),
            (2, [0.6, 0.1, 0.3, 0.2]),
            (3, [0.6, 0.7, 0.3, 0.2]),
            (4, [0.1, 0.7, 0.3, 0.2]),
            (5, [0.1, 0.1, 0.2, 0.3]),
            (6, [0.7, 0.1, 0.2, 0.3]),
            (7, [0.7, 0.6, 0.2, 0.3]),
            (8, [0.1, 0.6, 0.2, 0.3]),
        ];
        for (orientation, expected) in expected {
            let region = normalised_region(
                r#"{"x":100,"y":200,"width":300,"height":400,"coordinate_space":"original"}"#,
                Some(1000),
                Some(2000),
                orientation,
            )
            .unwrap();
            for (actual, expected) in [region.x, region.y, region.width, region.height]
                .into_iter()
                .zip(expected)
            {
                assert!(
                    (actual - expected).abs() < 0.00001,
                    "orientation {orientation}: {actual} != {expected}"
                );
            }
            // Legacy detections were already in preview coordinates before metadata scaling.
            let preview = normalised_region(
                r#"{"x":100,"y":200,"width":300,"height":400}"#,
                Some(1000),
                Some(2000),
                orientation,
            )
            .unwrap();
            assert!((preview.x - 0.1).abs() < 0.00001);
            assert!((preview.y - 0.1).abs() < 0.00001);
        }
    }
    #[test]
    fn photo_highlights_clip_to_the_image_and_reject_unusable_locations() {
        let region = normalised_region(
            r#"{"x":-100,"y":100,"width":300,"height":100}"#,
            Some(1000),
            Some(2000),
            1,
        )
        .unwrap();
        assert_eq!(region.x, 0.);
        assert!((region.width - 0.2).abs() < 0.00001);
        assert!(normalised_region(
            r#"{"x":1200,"y":0,"width":100,"height":100}"#,
            Some(1000),
            Some(2000),
            1
        )
        .is_none());
        assert!(normalised_region("{}", Some(1000), Some(2000), 1).is_none());
        assert!(
            normalised_region(r#"{"x":0,"y":0,"width":100,"height":100}"#, None, None, 1).is_none()
        );
    }
    fn fixture() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;
            CREATE TABLE afiles(id INTEGER PRIMARY KEY,name TEXT,has_faces INTEGER DEFAULT 0);
            CREATE TABLE persons(id INTEGER PRIMARY KEY AUTOINCREMENT,name TEXT,thumbnail BLOB,cover_face_id INTEGER,created_at INTEGER,is_manual INTEGER NOT NULL DEFAULT 0);
            CREATE TABLE faces(id INTEGER PRIMARY KEY AUTOINCREMENT,file_id INTEGER REFERENCES afiles(id),person_id INTEGER REFERENCES persons(id) ON DELETE SET NULL,embedding BLOB,bbox TEXT);
            INSERT INTO persons(id,name,is_manual) VALUES(1,'Ally',1),(2,'Steve',1),(3,'Person 3',0);
            INSERT INTO afiles(id,name) VALUES(1,'reference.jpg'),(2,'candidate.jpg'),(3,'other.jpg'),(4,'two-faces.jpg');").unwrap();
        crate::t_migration::migrate_face_review(&conn).unwrap();
        crate::t_migration::migrate_people_state(&conn).unwrap();
        for (id, file, person, confirmed, embedding) in [
            (1, 1, Some(1), true, [1.0_f32, 0.0]),
            (2, 2, Some(3), false, [0.99, 0.01]),
            (3, 3, Some(2), true, [0.0, 1.0]),
            (4, 4, None, false, [1.0, 0.0]),
            (5, 4, Some(1), true, [1.0, 0.0]),
        ] {
            let bytes: Vec<_> = embedding.iter().flat_map(|v| v.to_le_bytes()).collect();
            conn.execute("INSERT INTO faces(id,file_id,person_id,confirmed,embedding,bbox) VALUES(?1,?2,?3,?4,?5,'{}')",params![id,file,person,confirmed,bytes]).unwrap();
        }
        conn
    }
    fn request() -> ReviewRequest {
        ReviewRequest {
            person_id: Some(1),
            file_id: None,
            suggestions: true,
            offset: 0,
            limit: 36,
            max_distance: Some(0.65),
            not_faces: false,
            show_confirmed: false,
        }
    }
    fn correction(id: i64, old: Option<i64>, action: &str, person: Option<i64>) -> FaceEdit {
        FaceEdit {
            face_id: id,
            expected_person_id: old,
            revision: 0,
            action: action.into(),
            person_id: person,
            new_name: None,
            expected_name: None,
        }
    }
    #[test]
    fn ordinary_review_defaults_to_unconfirmed_and_show_all_does_not_change_decisions() {
        let conn = fixture();
        let mut review: ReviewRequest = serde_json::from_value(serde_json::json!({
            "personId":1,"fileId":null,"suggestions":false,"offset":0,"limit":36
        })).unwrap();
        assert!(!review.show_confirmed);
        assert_eq!(page(&conn,&review).unwrap().total,0);
        review.show_confirmed=true;
        let all=page(&conn,&review).unwrap();
        assert_eq!(all.faces.iter().map(|f|f.id).collect::<Vec<_>>(),vec![1,5]);
        assert!(all.faces.iter().all(|f|f.confirmed));
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM faces",[],|r|r.get::<_,i64>(0)).unwrap(),5);
        assert_eq!(conn.query_row("SELECT SUM(confirmed) FROM faces",[],|r|r.get::<_,i64>(0)).unwrap(),3);
    }
    #[test]
    fn confirmation_filter_runs_before_pagination_and_counts() {
        let conn=fixture();
        for id in 100..180 {
            conn.execute("INSERT INTO faces(id,file_id,person_id,confirmed,bbox) VALUES(?1,1,3,?2,'{}')",params![id,id%2==0]).unwrap();
        }
        let mut review=request();review.suggestions=false;review.person_id=Some(3);review.offset=5;review.limit=7;
        let unconfirmed=page(&conn,&review).unwrap();
        assert_eq!(unconfirmed.total,41);
        assert_eq!(unconfirmed.faces.len(),7);
        assert!(unconfirmed.has_more);
        assert!(unconfirmed.faces.iter().all(|f|!f.confirmed));
        review.show_confirmed=true;
        let all=page(&conn,&review).unwrap();
        assert_eq!(all.total,81);
        assert_eq!(all.faces.len(),7);
        assert!(all.faces.iter().any(|f|f.confirmed));
    }
    #[test]
    fn confirming_a_face_removes_it_from_the_unconfirmed_review_but_keeps_it_available_in_all() {
        let mut conn=fixture();
        let mut review=request();review.suggestions=false;review.person_id=Some(3);
        assert_eq!(page(&conn,&review).unwrap().faces[0].id,2);
        edit(&mut conn,&[correction(2,Some(3),"confirm",Some(3))]).unwrap();
        assert_eq!(page(&conn,&review).unwrap().total,0);
        review.show_confirmed=true;
        let all=page(&conn,&review).unwrap();
        assert_eq!(all.total,1);assert!(all.faces[0].confirmed);
    }
    #[test]
    fn photo_review_filters_confirmations_but_rejected_regions_remain_restorable() {
        let mut conn=fixture();
        let mut review=request();review.suggestions=false;review.person_id=None;review.file_id=Some(4);
        assert_eq!(page(&conn,&review).unwrap().faces.iter().map(|f|f.id).collect::<Vec<_>>(),vec![4]);
        review.show_confirmed=true;
        assert_eq!(page(&conn,&review).unwrap().total,2);
        edit(&mut conn,&[correction(5,Some(1),"not_face",None)]).unwrap();
        review.not_faces=true;review.show_confirmed=false;
        let rejected=page(&conn,&review).unwrap();
        assert_eq!(rejected.total,1);assert_eq!(rejected.faces[0].id,5);assert!(rejected.faces[0].confirmed);
    }
    #[test]
    fn suggestions_exclude_confirmed_faces_and_occupied_photos_and_remember_no() {
        let mut conn = fixture();
        let result = page(&conn, &request()).unwrap();
        assert_eq!(
            result.faces.iter().map(|f| f.id).collect::<Vec<_>>(),
            vec![2]
        );
        edit(&mut conn, &[correction(2, Some(3), "reject", Some(1))]).unwrap();
        assert!(page(&conn, &request()).unwrap().faces.is_empty());
        assert_eq!(
            conn.query_row("SELECT person_id FROM faces WHERE id=2", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            3
        );
        assert!(rejections(&conn).unwrap()[&2].contains(&1));
    }

    #[test]
    fn ignored_and_rejected_regions_stay_out_of_suggestions_and_have_a_restoration_view() {
        let mut conn=fixture();
        crate::t_people_state::set_ignored(&mut conn,3,"Person 3",false,true).unwrap();
        assert!(page(&conn,&request()).unwrap().faces.is_empty());
        assert!(!targets(&conn,"").unwrap().iter().any(|p|p.id==3));
        crate::t_people_state::set_ignored(&mut conn,3,"Person 3",true,false).unwrap();
        assert_eq!(page(&conn,&request()).unwrap().faces.len(),1);
        edit(&mut conn,&[correction(2,Some(3),"not_face",None)]).unwrap();
        assert!(page(&conn,&request()).unwrap().faces.is_empty());
        let mut rejected=request();rejected.suggestions=false;rejected.person_id=None;rejected.not_faces=true;
        let result=page(&conn,&rejected).unwrap();
        assert_eq!(result.faces.iter().map(|f|f.id).collect::<Vec<_>>(),vec![2]);
        assert!(result.faces[0].is_not_face);
        let mut restore=correction(2,Some(3),"restore_face",None);restore.revision=1;
        edit(&mut conn,&[restore]).unwrap();
        assert!(page(&conn,&rejected).unwrap().faces.is_empty());
        assert_eq!(page(&conn,&request()).unwrap().faces.len(),1);
    }
    #[test]
    fn confirming_a_suggestion_moves_only_that_face_and_keeps_a_stable_reference() {
        let mut conn = fixture();
        edit(&mut conn, &[correction(2, Some(3), "confirm", Some(1))]).unwrap();
        assert_eq!(
            crate::t_person_groups::manual_assignments(&conn).unwrap()[&2],
            1
        );
        assert_eq!(
            conn.query_row("SELECT person_id FROM faces WHERE id=3", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            2
        );
        assert!(page(&conn, &request()).unwrap().faces.is_empty());
    }
    #[test]
    fn stale_batch_is_atomic_and_does_not_leave_a_new_person_behind() {
        let mut conn = fixture();
        let mut first = correction(2, Some(3), "assign", None);
        first.new_name = Some("New person".into());
        let mut stale = correction(4, None, "confirm", Some(1));
        stale.revision = 9;
        assert!(edit(&mut conn, &[first, stale]).is_err());
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM persons", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            3
        );
        assert_eq!(
            conn.query_row("SELECT person_id FROM faces WHERE id=2", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            3
        );
    }
    #[test]
    fn correction_can_create_a_person_but_cannot_silently_duplicate_a_name() {
        let mut conn = fixture();
        let mut change = correction(2, Some(3), "assign", None);
        change.new_name = Some(" ally ".into());
        assert!(edit(&mut conn, &[change.clone()]).is_err());
        change.new_name = Some(" Dawn ".into());
        edit(&mut conn, &[change]).unwrap();
        let name = conn
            .query_row(
                "SELECT p.name FROM faces f JOIN persons p ON p.id=f.person_id WHERE f.id=2",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap();
        assert_eq!(name, "Dawn");
    }
    #[test]
    fn a_batch_reuses_a_new_person_for_multiple_staged_corrections() {
        let mut conn = fixture();
        let mut first = correction(2, Some(3), "assign", None);
        first.new_name = Some(" Dawn ".into());
        let mut second = correction(4, None, "assign", None);
        second.new_name = Some("dawn".into());
        edit(&mut conn, &[first, second]).unwrap();
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM persons", [], |r| r.get::<_,i64>(0)).unwrap(), 4);
        let assignments: Vec<(i64,bool)> = conn.prepare("SELECT person_id,confirmed FROM faces WHERE id IN(2,4) ORDER BY id").unwrap()
            .query_map([], |r| Ok((r.get(0)?,r.get(1)?))).unwrap().map(Result::unwrap).collect();
        assert_eq!(assignments, vec![(4,true),(4,true)]);
        assert_eq!(conn.query_row("SELECT name FROM persons WHERE id=4", [], |r| r.get::<_,String>(0)).unwrap(), "Dawn");
    }
    #[test]
    fn mixed_review_actions_commit_together_and_restore_only_selected_regions() {
        let mut conn = fixture();
        edit(&mut conn, &[correction(5,Some(1),"not_face",None)]).unwrap();
        let mut restore = correction(5,Some(1),"restore_face",None); restore.revision = 1;
        edit(&mut conn, &[
            correction(1,Some(1),"confirm",Some(1)),
            correction(2,Some(3),"not_face",None),
            correction(3,Some(2),"unassign",None),
            correction(4,None,"assign",Some(2)), restore,
        ]).unwrap();
        let rows: Vec<(Option<i64>,bool,bool,i64)> = conn.prepare("SELECT person_id,confirmed,is_not_face,review_revision FROM faces ORDER BY id").unwrap()
            .query_map([], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).unwrap().map(Result::unwrap).collect();
        assert_eq!(rows,vec![(Some(1),true,false,1),(Some(3),false,true,1),(None,true,false,1),(Some(2),true,false,1),(Some(1),true,false,2)]);
    }
    #[test]
    fn cross_page_batches_accept_more_than_sixty_faces_and_reject_excess_before_writing() {
        let mut conn = fixture();
        for id in 100..200 {
            conn.execute("INSERT INTO faces(id,file_id,person_id,bbox) VALUES(?1,1,3,'{}')",[id]).unwrap();
        }
        let edits: Vec<_> = (100..200).map(|id|correction(id,Some(3),"not_face",None)).collect();
        edit(&mut conn,&edits).unwrap();
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM faces WHERE is_not_face=1",[],|r|r.get::<_,i64>(0)).unwrap(),100);
        let excessive: Vec<_> = (1..=1001).map(|id|correction(id,None,"unassign",None)).collect();
        assert!(edit(&mut conn,&excessive).unwrap_err().contains("1,000"));
        assert_eq!(conn.query_row("SELECT review_revision FROM faces WHERE id=1",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    }
    #[test]
    fn manual_unassignment_stays_out_of_automatic_clustering() {
        let mut conn = fixture();
        edit(&mut conn, &[correction(2, Some(3), "unassign", None)]).unwrap();
        assert!(!conn
            .query_row(
                "SELECT confirmed=0 OR person_id IS NOT NULL FROM faces WHERE id=2",
                [],
                |r| r.get::<_, bool>(0)
            )
            .unwrap());
        assert!(page(&conn, &request()).unwrap().faces.is_empty());
    }
    #[test]
    fn target_search_reaches_beyond_the_first_page_and_checks_stale_names() {
        let mut conn = fixture();
        for n in 10..160 {
            conn.execute(
                "INSERT INTO persons(id,name,is_manual) VALUES(?1,?2,1)",
                params![n, format!("Named {n}")],
            )
            .unwrap();
        }
        assert_eq!(targets(&conn, "#159").unwrap()[0].id, 159);
        assert_eq!(targets(&conn, "Named 159").unwrap()[0].id, 159);
        let mut change = correction(2, Some(3), "assign", Some(1));
        change.expected_name = Some("Changed".into());
        assert!(edit(&mut conn, &[change]).is_err());
    }
    #[test]
    fn crop_uses_detection_coordinates_and_rejects_invalid_bounds() {
        let image = image::DynamicImage::new_rgb8(100, 100);
        assert!(crop(&image, r#"{"x":10,"y":20,"width":20,"height":30}"#).is_some());
        assert!(crop(&image, r#"{"x":120,"y":20,"width":20,"height":30}"#).is_none());
        assert!(crop(&image, r#"{"x":10,"y":20,"width":0,"height":30}"#).is_none());
    }
    #[test]
    fn crops_scale_metadata_coordinates_to_the_cached_preview_and_rotate_only_originals() {
        let image = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(200, 100, |x, y| {
            image::Rgb([x as u8, y as u8, 0])
        }));
        let preview = crop_in_frame(
            &image,
            r#"{"x":1500,"y":200,"width":200,"height":100}"#,
            Some(2000),
            Some(1000),
            6,
        )
        .unwrap();
        let original=crop_in_frame(&image,r#"{"x":200,"y":300,"width":100,"height":200,"coordinate_space":"original","reference_width":1000,"reference_height":2000}"#,Some(1000),Some(2000),6).unwrap();
        use image::GenericImageView;
        for crop in [preview, original] {
            let pixel = crop.get_pixel(crop.width() / 2, crop.height() / 2);
            assert!((158..=162).contains(&pixel[0]), "red {}", pixel[0]);
            assert!((23..=27).contains(&pixel[1]), "green {}", pixel[1]);
        }
    }
}

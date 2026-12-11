/**
 * Face Recognition module
 * Handles face detection (SCRFD) and embedding (ArcFace ResNet50) using ONNX Runtime.
 */
use crate::{t_cluster, t_common, t_face_align, t_sqlite};
use image::DynamicImage;
use ort::{
    inputs,
    session::{Session, builder::GraphOptimizationLevel},
    value::Value,
};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::{AppHandle, Emitter};

// cancellation token for face indexing
#[derive(Clone)]
pub struct FaceIndexCancellation(pub Arc<Mutex<bool>>);

// detailed status for face indexing
#[derive(Clone)]
pub struct FaceIndexingStatus(pub Arc<Mutex<bool>>);

// face indexing progress
#[derive(Clone, serde::Serialize)]
pub struct FaceIndexProgress {
    pub current: usize,
    pub total: usize,
    pub faces_found: usize,
    pub phase: String,
}

#[derive(Clone)]
pub struct FaceIndexProgressState(pub Arc<Mutex<FaceIndexProgress>>);

// face stats
#[derive(Clone, serde::Serialize)]
pub struct FaceStats {
    pub total: usize,
    pub processed: usize,
    pub unprocessed: usize,
    pub faces: usize,
}

/// Detected face bounding box and landmarks
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaceBox {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub confidence: f32,
    pub landmarks: Option<Vec<(f32, f32)>>, // 5 facial landmarks
}

impl FaceBox {
    fn scaled(&self, scale_x: f32, scale_y: f32) -> Self {
        let mut face = self.clone();
        face.x *= scale_x;
        face.y *= scale_y;
        face.width *= scale_x;
        face.height *= scale_y;
        if let Some(points) = &mut face.landmarks {
            for (x, y) in points {
                *x *= scale_x;
                *y *= scale_y;
            }
        }
        face
    }
}

/// Face with embedding
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaceData {
    pub bbox: FaceBox,
    pub embedding: Vec<f32>,
}

struct Anchor {
    cx: f32,
    cy: f32,
}

pub struct FaceEngine {
    pub(crate) timings: Option<crate::t_face_performance::Timings>,
    pub(crate) fast_detail_resize: bool,
    detection_model: Option<Session>, // SCRFD
    embedding_model: Option<Session>, // ArcFace ResNet50
}

impl FaceEngine {
    pub fn new() -> Self {
        Self {
            timings: None,
            fast_detail_resize: true,
            detection_model: None,
            embedding_model: None,
        }
    }

    pub fn load_models(&mut self, app: &AppHandle) -> Result<(), String> {
        let resource_dir = crate::t_ai::AiEngine::resource_model_dir(app)?;
        self.load_models_from_dir(&resource_dir)
    }

    pub(crate) fn load_models_from_dir(&mut self, resource_dir: &Path) -> Result<(), String> {
        if self.is_loaded() {
            return Ok(());
        }

        let detection_model_path = resource_dir.join(t_common::DETECTION_MODEL);
        let embedding_model_path = resource_dir.join(t_common::EMBEDDING_MODEL);

        // Check if models exist
        if !detection_model_path.exists() {
            return Err(format!(
                "Detection model not found at {:?}",
                detection_model_path
            ));
        }
        if !embedding_model_path.exists() {
            return Err(format!(
                "Embedding model not found at {:?}",
                embedding_model_path
            ));
        }

        // Load Detection Model (SCRFD)
        let detection_model = Session::builder()
            .map_err(|e| e.to_string())?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| e.to_string())?
            .with_intra_threads(4)
            .map_err(|e| e.to_string())?
            .commit_from_file(&detection_model_path)
            .map_err(|e| format!("Failed to load detection model: {}", e))?;

        // Load Embedding Model (ArcFace ResNet50)
        let embedding_model = Session::builder()
            .map_err(|e| e.to_string())?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| e.to_string())?
            .with_intra_threads(4)
            .map_err(|e| e.to_string())?
            .commit_from_file(&embedding_model_path)
            .map_err(|e| format!("Failed to load embedding model: {}", e))?;

        // Publish both sessions together so a failed load can be retried.
        self.detection_model = Some(detection_model);
        self.embedding_model = Some(embedding_model);

        Ok(())
    }

    pub(crate) fn record_time(&mut self, stage: &'static str, started: Instant) {
        if let Some(timings) = &mut self.timings {
            timings.record(stage, started);
        }
    }

    pub fn is_loaded(&self) -> bool {
        self.detection_model.is_some() && self.embedding_model.is_some()
    }

    /// Detect faces implementation (from DynamicImage)
    fn detect_faces(&mut self, img: &DynamicImage) -> Result<Vec<FaceBox>, String> {
        let original_width = img.width() as f32;
        let original_height = img.height() as f32;

        // SCRFD accepts a square input with dimensions divisible by 32.
        // Optimization: For small images (like thumbnails ~512px), use their native size slightly rounded up.
        // For large images, downscale to 640px max dimension.
        let max_dim = original_width.max(original_height);
        let target_size = if max_dim < 640.0 {
            // Round up to nearest multiple of 32
            ((max_dim as u32 + 31) / 32) * 32
        } else {
            640
        };
        // Resize preserving aspect ratio (Letterbox)
        // Use max dimension to fit within target
        let scale = (target_size as f32) / original_width.max(original_height);
        // Use round() to minimize truncation error
        let new_w = (original_width * scale).round() as u32;
        let new_h = (original_height * scale).round() as u32;

        let rgb_buf; // Owned buffer if needed
        let rgb_img = if new_w == img.width() && new_h == img.height() {
            // Optimization: Skip resize if unnecessary
            if let Some(buf) = img.as_rgb8() {
                buf
            } else {
                rgb_buf = img.to_rgb8();
                &rgb_buf
            }
        } else {
            rgb_buf = img
                .resize_exact(new_w, new_h, image::imageops::FilterType::Triangle)
                .into_rgb8();
            &rgb_buf
        };

        // The image crate already supplies RGB. Normalize the top-left image
        // and black padding in the same channel order as InsightFace.
        let array = t_face_align::rgb_input(rgb_img, target_size, 128.0);

        let input_value = Value::from_array(array).map_err(|e| e.to_string())?;

        // Use block scope to ensure outputs is dropped before calling nms
        let mut faces = {
            let outputs = self
                .detection_model
                .as_mut()
                .unwrap()
                .run(inputs!["input.1" => input_value])
                .map_err(|e| format!("Detection inference error: {}", e))?;

            let mut all_detections = Vec::new();
            let strides = [8, 16, 32];
            let min_sizes = [[16, 32], [64, 128], [256, 512]]; // Standard RetinaFace config

            // Map output indices based on observation
            // Scores, Boxes, Landmarks indices per stride
            let indices = [
                (0, 3, 6), // Stride 8
                (1, 4, 7), // Stride 16
                (2, 5, 8), // Stride 32
            ];

            let confidence_threshold = 0.6;

            for (i, &stride) in strides.iter().enumerate() {
                let (score_idx, box_idx, landmark_idx) = indices[i];

                let scores_tensor = &outputs[score_idx];
                let boxes_tensor = &outputs[box_idx];
                let landmarks_tensor = &outputs[landmark_idx];

                let (_, scores_data) = scores_tensor
                    .try_extract_tensor::<f32>()
                    .map_err(|e| format!("Failed stride {} scores: {}", stride, e))?;
                let (_, boxes_data) = boxes_tensor
                    .try_extract_tensor::<f32>()
                    .map_err(|e| format!("Failed stride {} boxes: {}", stride, e))?;
                let (_, landmarks_data) = landmarks_tensor
                    .try_extract_tensor::<f32>()
                    .map_err(|e| format!("Failed stride {} landmarks: {}", stride, e))?;

                let feature_map_w = target_size / stride;
                let feature_map_h = target_size / stride;
                let anchors =
                    Self::generate_anchors(stride, &min_sizes[i], feature_map_w, feature_map_h);
                if scores_data.len() != anchors.len()
                    || boxes_data.len() != anchors.len() * 4
                    || landmarks_data.len() != anchors.len() * 10
                {
                    return Err(format!(
                        "Unexpected stride {} face detector output dimensions",
                        stride
                    ));
                }

                for (j, anchor) in anchors.iter().enumerate() {
                    let score = scores_data[j];
                    if score < confidence_threshold {
                        continue;
                    }

                    // Decode box: [l, t, r, b] (distances from center, normalized by stride)
                    // This assumes SCRFD model (det_10g.onnx) which outputs distances
                    let l = boxes_data[j * 4];
                    let t = boxes_data[j * 4 + 1];
                    let r = boxes_data[j * 4 + 2];
                    let b = boxes_data[j * 4 + 3];

                    // SCRFD uses stride-scaled distances
                    // x1 = cx - l * stride
                    // y1 = cy - t * stride
                    // x2 = cx + r * stride
                    // y2 = cy + b * stride

                    let x1 = anchor.cx - l * stride as f32;
                    let y1 = anchor.cy - t * stride as f32;
                    let x2 = anchor.cx + r * stride as f32;
                    let y2 = anchor.cy + b * stride as f32;

                    // Scale back to original image
                    // Use effective scale factors derived from actual resized dimensions
                    let inv_scale_x = original_width / new_w as f32;
                    let inv_scale_y = original_height / new_h as f32;
                    let Some(landmarks) = t_face_align::decode_landmarks(
                        &landmarks_data[j * 10..(j + 1) * 10],
                        (anchor.cx, anchor.cy),
                        stride as f32,
                        (inv_scale_x, inv_scale_y),
                    ) else {
                        continue;
                    };

                    // Scale directly (no padding offset)
                    let original_x1 = x1 * inv_scale_x;
                    let original_y1 = y1 * inv_scale_y;
                    let original_x2 = x2 * inv_scale_x;
                    let original_y2 = y2 * inv_scale_y;

                    all_detections.push(FaceBox {
                        x: original_x1,
                        y: original_y1,
                        width: original_x2 - original_x1,
                        height: original_y2 - original_y1,
                        confidence: score,
                        landmarks: Some(landmarks.to_vec()),
                    });
                }
            }

            all_detections
        };

        // Non-maximum suppression
        faces = self.nms(faces, 0.4);

        if faces.is_empty() {
            // No faces found after NMS
        }

        Ok(faces)
    }

    /// Generate anchors for a specific stride
    fn generate_anchors(
        stride: u32,
        min_sizes: &[u32],
        feature_w: u32,
        feature_h: u32,
    ) -> Vec<Anchor> {
        let mut anchors =
            Vec::with_capacity((feature_w * feature_h * min_sizes.len() as u32) as usize);

        for y in 0..feature_h {
            for x in 0..feature_w {
                for &_min_size in min_sizes {
                    // Dense anchor centers
                    // Adjusted to 0.0 (top-left) from 0.5 (center) to fix systematic bottom-right shift
                    let cx = (x as f32) * stride as f32;
                    let cy = (y as f32) * stride as f32;

                    anchors.push(Anchor { cx, cy });
                }
            }
        }
        anchors
    }

    /// Get face embedding implementation (from DynamicImage)
    fn get_face_embedding(
        &mut self,
        img: &DynamicImage,
        bbox: &FaceBox,
    ) -> Result<Vec<f32>, String> {
        let alignment_started = Instant::now();
        let landmarks = bbox
            .landmarks
            .as_deref()
            .ok_or("Missing face alignment landmarks")?;
        let rgb_buf;
        let rgb_img = if let Some(buf) = img.as_rgb8() {
            buf
        } else {
            rgb_buf = img.to_rgb8();
            &rgb_buf
        };
        let aligned = t_face_align::align_face(rgb_img, landmarks)?;
        let array = t_face_align::rgb_input(&aligned, t_face_align::FACE_SIZE, 127.5);

        let input_value = Value::from_array(array).map_err(|e| e.to_string())?;
        self.record_time("alignment_and_input", alignment_started);
        let inference_started = Instant::now();
        let outputs = self
            .embedding_model
            .as_mut()
            .unwrap()
            .run(inputs!["input.1" => input_value])
            .map_err(|e| format!("Embedding inference error: {}", e))?;

        let embedding = &outputs[0];
        let (_, embedding_data) = embedding
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("Failed to extract embedding: {}", e))?;

        // Normalize embedding to unit vector
        let emb_vec = embedding_data.to_vec();
        let norm: f32 = emb_vec.iter().map(|x| x * x).sum::<f32>().sqrt();
        if !norm.is_finite() || norm <= f32::EPSILON {
            return Err("Invalid face embedding norm".to_string());
        }
        let normalized: Vec<f32> = emb_vec.iter().map(|x| x / norm).collect();

        drop(outputs);
        self.record_time("embedding_inference", inference_started);
        Ok(normalized)
    }

    /// Compute cosine similarity between two embeddings
    #[allow(dead_code)]
    pub fn compare_faces(emb1: &[f32], emb2: &[f32]) -> f32 {
        if emb1.len() != emb2.len() {
            return 0.0;
        }
        // Embeddings are already normalized, so dot product = cosine similarity
        emb1.iter().zip(emb2.iter()).map(|(a, b)| a * b).sum()
    }

    /// Process image: detect all faces and get embeddings
    /// Filters out low-quality faces (low confidence, small size, blurry)
    pub fn process_image(
        &mut self,
        image_path: &str,
    ) -> Result<(Vec<FaceData>, (u32, u32)), String> {
        let img = image::open(image_path).map_err(|e| format!("Failed to open image: {}", e))?;
        self.process_dynamic_image(&img, None)
    }

    pub fn process_image_from_bytes(
        &mut self,
        image_bytes: &[u8],
        original_path: Option<&str>,
    ) -> Result<(Vec<FaceData>, (u32, u32)), String> {
        let started = Instant::now();
        let img = image::load_from_memory(image_bytes)
            .map_err(|e| format!("Failed to load image from memory: {}", e))?;
        self.record_time("preview_decode", started);
        self.process_dynamic_image(&img, original_path)
    }

    fn process_dynamic_image(
        &mut self,
        img: &DynamicImage,
        original_path: Option<&str>,
    ) -> Result<(Vec<FaceData>, (u32, u32)), String> {
        let started = Instant::now();
        let faces = self.detect_faces(img)?;
        self.record_time("preview_detection", started);

        let mut results = Vec::new();
        let mut original = None;
        let mut original_attempted = false;
        for face in faces {
            // Filter 1: Skip low confidence faces
            if face.confidence < t_common::MIN_CONFIDENCE {
                continue;
            }

            // Filter 2: Skip very small faces (likely background people)
            // let face_area = face.width * face.height;
            // let img_width = img.width() as f32;
            // let img_height = img.height() as f32;
            // let img_area = img_width * img_height;
            // if face_area / img_area < t_common::MIN_FACE_RATIO {
            //     continue;
            // }

            // Filter 3: Skip faces smaller than minimum pixel size
            // if face.width < t_common::MIN_FACE_SIZE || face.height < t_common::MIN_FACE_SIZE {
            //     continue;
            // }

            // Filter 4: Skip blurry faces
            let started = Instant::now();
            let blur_score = self.calculate_blur_score(img, &face);
            self.record_time("quality_filter", started);
            if blur_score < t_common::MIN_BLUR_SCORE {
                continue;
            }

            // Load detail once, only when a usable face was detected. Cached
            // previews can reduce a recognizable face to just 10-40 pixels.
            if !original_attempted {
                original = original_path.and_then(|path| {
                    load_local_face_original_profiled(
                        path,
                        self.timings.as_mut(),
                        self.fast_detail_resize,
                    )
                });
                original_attempted = true;
            }
            let embedding = if let Some(original) = &original {
                let scaled = face.scaled(
                    original.width() as f32 / img.width() as f32,
                    original.height() as f32 / img.height() as f32,
                );
                let started = Instant::now();
                let refined = self.refine_face(original, &scaled).unwrap_or(scaled);
                self.record_time("landmark_refinement", started);
                self.get_face_embedding(original, &refined)?
            } else {
                self.get_face_embedding(img, &face)?
            };
            results.push(FaceData {
                bbox: face,
                embedding,
            });
        }

        Ok((results, (img.width(), img.height())))
    }

    /// Refine landmarks using detailed local pixels around the detected face.
    fn refine_face(&mut self, original: &DynamicImage, expected: &FaceBox) -> Option<FaceBox> {
        let x = (expected.x - expected.width * 0.5).max(0.0) as u32;
        let y = (expected.y - expected.height * 0.5).max(0.0) as u32;
        let right = (expected.x + expected.width * 1.5).clamp(0.0, original.width() as f32) as u32;
        let bottom =
            (expected.y + expected.height * 1.5).clamp(0.0, original.height() as f32) as u32;
        if right <= x || bottom <= y {
            return None;
        }
        let crop = original.crop_imm(x, y, right - x, bottom - y);
        let mut candidates = self.detect_faces(&crop).ok()?;
        for face in &mut candidates {
            face.x += x as f32;
            face.y += y as f32;
            if let Some(points) = &mut face.landmarks {
                for (px, py) in points {
                    *px += x as f32;
                    *py += y as f32;
                }
            }
        }
        candidates
            .into_iter()
            .filter(|face| self.iou(face, expected) > 0.3)
            .max_by(|a, b| self.iou(a, expected).total_cmp(&self.iou(b, expected)))
    }

    /// Calculate blur score using Variance of Laplacian
    /// Optimized: Uses Welford's online algorithm to avoid allocating a large vector
    fn calculate_blur_score(&self, img: &DynamicImage, bbox: &FaceBox) -> f32 {
        let x = bbox.x.max(0.0) as u32;
        let y = bbox.y.max(0.0) as u32;
        // Check bounds to ensure we don't crash on cropping
        let w = bbox.width.min(img.width() as f32 - bbox.x) as u32;
        let h = bbox.height.min(img.height() as f32 - bbox.y) as u32;

        if w < 3 || h < 3 {
            return 0.0;
        }

        let crop = img.crop_imm(x, y, w, h).to_luma8();
        let (width, height) = crop.dimensions();

        // Online variance calculation (Welford's algorithm)
        let mut count = 0usize;
        let mut m2 = 0.0;
        let mut mean = 0.0;

        for y in 1..height - 1 {
            for x in 1..width - 1 {
                let p = crop.get_pixel(x, y).0[0] as i16;
                let top = crop.get_pixel(x, y - 1).0[0] as i16;
                let bottom = crop.get_pixel(x, y + 1).0[0] as i16;
                let left = crop.get_pixel(x - 1, y).0[0] as i16;
                let right = crop.get_pixel(x + 1, y).0[0] as i16;

                let sum = top + bottom + left + right - 4 * p;
                let val = sum as f32;

                count += 1;
                let delta = val - mean;
                mean += delta / count as f32;
                let delta2 = val - mean;
                m2 += delta * delta2;
            }
        }

        if count < 2 {
            return 0.0;
        }

        // Variance
        m2 / (count as f32)
    }

    /// Non-maximum suppression
    fn nms(&self, mut boxes: Vec<FaceBox>, iou_threshold: f32) -> Vec<FaceBox> {
        boxes.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));

        let mut keep = Vec::new();
        let mut suppressed = vec![false; boxes.len()];

        for i in 0..boxes.len() {
            if suppressed[i] {
                continue;
            }
            keep.push(boxes[i].clone());

            for j in (i + 1)..boxes.len() {
                if suppressed[j] {
                    continue;
                }
                if self.iou(&boxes[i], &boxes[j]) > iou_threshold {
                    suppressed[j] = true;
                }
            }
        }

        keep
    }

    /// Intersection over Union
    /// Optimized: Simplified redundant max(0.0) for valid boxes
    fn iou(&self, a: &FaceBox, b: &FaceBox) -> f32 {
        let x1 = a.x.max(b.x);
        let y1 = a.y.max(b.y);
        let x2 = (a.x + a.width).min(b.x + b.width);
        let y2 = (a.y + a.height).min(b.y + b.height);

        if x2 <= x1 || y2 <= y1 {
            return 0.0;
        }

        let inter_area = (x2 - x1) * (y2 - y1);
        let a_area = a.width * a.height;
        let b_area = b.width * b.height;

        inter_area / (a_area + b_area - inter_area)
    }
}

#[derive(Clone)]
pub struct FaceState(pub std::sync::Arc<Mutex<FaceEngine>>);

#[cfg(test)]
fn load_local_face_original(path: &str) -> Option<DynamicImage> {
    load_local_face_original_profiled(path, None, true)
}
fn load_local_face_original_profiled(
    path: &str,
    mut timings: Option<&mut crate::t_face_performance::Timings>,
    fast_resize: bool,
) -> Option<DynamicImage> {
    if !crate::t_utils::content_readable(path) {
        return None;
    }
    let started = Instant::now();
    let image = image::open(path).ok()?;
    if let Some(t) = timings.as_deref_mut() {
        t.record("original_read_decode", started);
    }
    let started = Instant::now();
    let image =
        crate::t_image::apply_orientation(image, crate::t_image::get_image_orientation(path));
    if let Some(t) = timings.as_deref_mut() {
        t.record("original_orientation", started);
    }
    let started = Instant::now();
    let image = if image.width().max(image.height()) > 4096 {
        if fast_resize {
            resize_face_detail(&image, 4096)
                .unwrap_or_else(|| image.resize(4096, 4096, image::imageops::FilterType::Lanczos3))
        } else {
            image.resize(4096, 4096, image::imageops::FilterType::Lanczos3)
        }
    } else {
        image
    };
    if let Some(t) = timings {
        t.record("original_resize", started);
    }
    Some(image)
}

// Keep the original Lanczos3 method for unsupported colour formats. JPEG's
// RGB8 path can use the SIMD resizer already shipped for photo thumbnails.
fn resize_face_detail(image: &DynamicImage, limit: u32) -> Option<DynamicImage> {
    use fast_image_resize as fir;
    let rgb = image.as_rgb8()?;
    let (width, height) = rgb.dimensions();
    if width == 0 || height == 0 || limit == 0 {
        return None;
    }
    let ratio = f64::from(limit) / f64::from(width.max(height));
    let new_width = (f64::from(width) * ratio).round().max(1.0) as u32;
    let new_height = (f64::from(height) * ratio).round().max(1.0) as u32;
    let source =
        fir::images::ImageRef::new(width, height, rgb.as_raw(), fir::PixelType::U8x3).ok()?;
    let mut target = fir::images::Image::new(new_width, new_height, fir::PixelType::U8x3);
    fir::Resizer::new()
        .resize(
            &source,
            &mut target,
            &fir::ResizeOptions::new()
                .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Lanczos3)),
        )
        .ok()?;
    image::RgbImage::from_raw(new_width, new_height, target.into_vec()).map(DynamicImage::ImageRgb8)
}

pub fn run_face_indexing(
    app_handle: AppHandle,
    face_state: FaceState,
    cancel_token_struct: FaceIndexCancellation,
    status_token_struct: FaceIndexingStatus,
    progress_token_struct: FaceIndexProgressState,
    cluster_epsilon: Option<f32>,
) -> Result<(), String> {
    let cancel_token = cancel_token_struct.0.clone();
    let status_token = status_token_struct.0.clone();
    let progress_token = progress_token_struct.0.clone();
    // Use provided epsilon or default to 0.42
    let epsilon = cluster_epsilon.unwrap_or(0.42);

    // Check if already running
    {
        let mut running = status_token.lock().unwrap();
        if *running {
            return Err("Face indexing is already running".to_string());
        }
        *running = true;
    }

    // Reset cancellation flag
    *cancel_token.lock().unwrap() = false;

    // Reset progress
    {
        let mut progress = progress_token.lock().unwrap();
        progress.current = 0;
        progress.total = 0;
        progress.faces_found = 0;
        progress.phase = "indexing".to_string();
    }

    tauri::async_runtime::spawn(async move {
        // 1. Initialization
        let reset_status = || {
            if let Ok(mut running) = status_token.lock() {
                *running = false;
            }
        };

        // Load models if not already loaded
        {
            let mut engine = face_state.0.lock().unwrap();
            if !engine.is_loaded() {
                if let Err(e) = engine.load_models(&app_handle) {
                    eprintln!("Failed to load face models: {}", e);
                    let _ = app_handle.emit(
                        "face_index_finished",
                        serde_json::json!({
                            "total_faces": 0,
                            "total_persons": 0,
                            "cancelled": false,
                            "error": e.to_string()
                        }),
                    );
                    reset_status();
                    return;
                }
            }
        }

        // 2. Preparation (Get files and stats)
        let (processed_count, existing_faces_count) = match t_sqlite::Face::get_stats() {
            Ok(s) => s,
            Err(e) => {
                eprintln!("Failed to get stats: {}", e);
                (0, 0)
            }
        };

        let files = match t_sqlite::Face::get_unprocessed_image_files() {
            Ok(f) => f,
            Err(e) => {
                eprintln!("Failed to get unprocessed files: {}", e);
                let _ = app_handle.emit(
                    "face_index_finished",
                    serde_json::json!({
                        "total_faces": 0,
                        "total_persons": 0,
                        "cancelled": false,
                        "error": e
                    }),
                );
                reset_status();
                return;
            }
        };

        let total_files = processed_count + files.len();
        let mut total_faces = existing_faces_count;
        let mut current = processed_count;

        // Init progress
        {
            let mut progress = progress_token.lock().unwrap();
            progress.total = total_files;
            progress.current = current;
            progress.faces_found = total_faces;
            progress.phase = "indexing".to_string();
        }

        let _ = app_handle.emit(
            "face_index_progress",
            serde_json::json!({
                "current": current,
                "total": total_files,
                "faces_found": total_faces,
                "phase": "indexing"
            }),
        );

        // 3. Image Processing Loop
        let mut cancelled = false;
        let db_conn = match t_sqlite::open_conn() {
            Ok(conn) => conn,
            Err(e) => {
                eprintln!("Failed to open DB connection for face indexing: {}", e);
                let _ = app_handle.emit(
                    "face_index_finished",
                    serde_json::json!({
                        "total_faces": 0,
                        "total_persons": 0,
                        "cancelled": false,
                        "error": e
                    }),
                );
                reset_status();
                return;
            }
        };

        let mut last_progress_update = Instant::now();
        for (file_id, file_path, width, height) in files {
            if *cancel_token.lock().unwrap() {
                cancelled = true;
                break;
            }

            current += 1;

            // Optimization: Try to use thumbnail first
            // We need to know if we used a thumbnail to scale the bbox
            let thumb = t_sqlite::AThumb::fetch(file_id);
            // Reading the online-only original would download it; retry once it is local.
            if !matches!(&thumb, Ok(Some(t)) if t.thumb_data.is_some())
                && crate::t_utils::is_cloud_only_path(&file_path)
            {
                continue;
            }
            let mut engine = face_state.0.lock().unwrap();
            let load_original = |engine: &mut FaceEngine| {
                if !crate::t_utils::content_readable(&file_path) {
                    return Err("Skipped: the original is not local".to_string());
                }
                engine.process_image(&file_path)
            };
            let (process_result, used_thumb) = match thumb {
                Ok(Some(thumb)) if thumb.thumb_data.is_some() => {
                    let thumb_bytes = thumb.thumb_data.as_ref().unwrap();
                    match engine.process_image_from_bytes(thumb_bytes, Some(&file_path)) {
                        Ok(res) => (Ok(res), true),
                        Err(_) => (load_original(&mut engine), false),
                    }
                }
                _ => (load_original(&mut engine), false),
            };

            match process_result {
                Ok((mut faces, (proc_w, proc_h))) => {
                    // If we used a thumbnail, scale bbox to original size
                    if used_thumb {
                        let scale_x = width as f32 / proc_w as f32;
                        let scale_y = height as f32 / proc_h as f32;

                        for face in &mut faces {
                            face.bbox.x *= scale_x;
                            face.bbox.y *= scale_y;
                            face.bbox.width *= scale_x;
                            face.bbox.height *= scale_y;
                            if let Some(landmarks) = &mut face.bbox.landmarks {
                                for (x, y) in landmarks {
                                    *x *= scale_x;
                                    *y *= scale_y;
                                }
                            }
                        }
                    }

                    let has_faces = !faces.is_empty();
                    let status = if has_faces { 1 } else { 2 };

                    if let Err(e) =
                        t_sqlite::Face::mark_scanned_with_conn(&db_conn, file_id, status)
                    {
                        eprintln!("Failed to mark file {} as scanned: {}", file_id, e);
                    }

                    if has_faces {
                        for face_data in &faces {
                            let bbox_json = serde_json::json!({
                                "x": face_data.bbox.x,
                                "y": face_data.bbox.y,
                                "width": face_data.bbox.width,
                                "height": face_data.bbox.height,
                                "confidence": face_data.bbox.confidence,
                                "reference_width": width,
                                "reference_height": height,
                                "coordinate_space": if used_thumb { "preview_scaled" } else { "original" },
                            })
                            .to_string();

                            match t_sqlite::Face::add_with_conn(
                                &db_conn,
                                file_id,
                                &bbox_json,
                                &face_data.embedding,
                            ) {
                                Ok(_) => total_faces += 1,
                                Err(e) => eprintln!("Failed to store face: {}", e),
                            }
                        }
                    }
                }
                Err(e) => {
                    if !crate::t_utils::content_readable(&file_path) {
                        continue;
                    }
                    eprintln!("Failed to process image {}: {}", file_path, e);
                    // Do not retry files the decoder cannot read on every resume.
                    // Status 2 means the image was processed without a face result.
                    if let Err(mark_error) =
                        t_sqlite::Face::mark_scanned_with_conn(&db_conn, file_id, 2)
                    {
                        eprintln!(
                            "Failed to mark unreadable file {} as skipped: {}",
                            file_id, mark_error
                        );
                    }
                }
            }

            // Slow photos should still advance the display between ten-file batches.
            if current % 10 == 0
                || current == total_files
                || last_progress_update.elapsed().as_millis() >= 500
            {
                last_progress_update = Instant::now();
                {
                    let mut progress = progress_token.lock().unwrap();
                    progress.current = current;
                    progress.faces_found = total_faces;
                }

                let _ = app_handle.emit(
                    "face_index_progress",
                    serde_json::json!({
                        "current": current,
                        "total": total_files,
                        "faces_found": total_faces,
                        "phase": "indexing"
                    }),
                );
            }
        }

        if cancelled {
            let _ = app_handle.emit(
                "face_index_finished",
                serde_json::json!({
                    "total_faces": total_faces,
                    "total_persons": 0,
                    "cancelled": true
                }),
            );
            reset_status();
            return;
        }

        // 4. Clustering
        {
            let mut progress = progress_token.lock().unwrap();
            progress.phase = "clustering".to_string();
        }

        let _ = app_handle.emit(
            "face_index_progress",
            serde_json::json!({
                "current": total_files,
                "total": total_files,
                "faces_found": total_faces,
                "phase": "clustering"
            }),
        );

        let cancel_token_cluster = cancel_token.clone();
        let total_persons = match t_cluster::cluster_faces(
            epsilon,
            |progress| {
                let _ = app_handle.emit(
                    "cluster_progress",
                    serde_json::json!({
                        "phase": progress.phase,
                        "current": progress.current,
                        "total": progress.total,
                    }),
                );
            },
            || {
                // Check if user has cancelled
                *cancel_token_cluster.lock().unwrap()
            },
        ) {
            Ok(count) => count,
            Err(e) => {
                eprintln!("Clustering failed: {}", e);
                0
            }
        };
        let cancelled_during_cluster = *cancel_token.lock().unwrap();

        // 5. Finished
        let _ = app_handle.emit(
            "face_index_finished",
            serde_json::json!({
                "total_faces": total_faces,
                "total_persons": total_persons,
                "cancelled": cancelled_during_cluster
            }),
        );
        reset_status();
    });

    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn accelerated_lanczos_detail_keeps_dimensions_and_pixel_quality() {
        for (width, height) in [(321, 209), (209, 321), (1200, 50)] {
            let image =
                image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(width, height, |x, y| {
                    image::Rgb([
                        ((x * 3 + y) % 256) as u8,
                        ((x + y * 2) % 256) as u8,
                        ((x / 8 + y / 8) % 2 * 200) as u8,
                    ])
                }));
            let reference = image
                .resize(128, 128, image::imageops::FilterType::Lanczos3)
                .to_rgb8();
            let accelerated = super::resize_face_detail(&image, 128).unwrap().to_rgb8();
            assert_eq!(reference.dimensions(), accelerated.dimensions());
            let error: f64 = reference
                .as_raw()
                .iter()
                .zip(accelerated.as_raw())
                .map(|(a, b)| a.abs_diff(*b) as f64)
                .sum();
            assert!(
                error / (reference.as_raw().len() as f64) < 1.0,
                "Lanczos output changed substantially"
            );
        }
    }
    #[test]
    fn unusual_colour_formats_keep_the_reference_resizer() {
        for image in [
            image::DynamicImage::new_rgba8(320, 240),
            image::DynamicImage::new_luma16(320, 240),
        ] {
            assert!(super::resize_face_detail(&image, 128).is_none());
        }
        assert!(super::resize_face_detail(&image::DynamicImage::new_rgb8(320, 240), 0).is_none());
    }

    use super::*;

    #[test]
    fn detailed_face_coordinates_scale_bounds_and_landmarks_together() {
        let face = FaceBox {
            x: 10.0,
            y: 20.0,
            width: 30.0,
            height: 40.0,
            confidence: 0.9,
            landmarks: Some(vec![(15.0, 25.0), (25.0, 25.0)]),
        };
        let scaled = face.scaled(4.0, 3.0);
        assert_eq!(
            (scaled.x, scaled.y, scaled.width, scaled.height),
            (40.0, 60.0, 120.0, 120.0)
        );
        assert_eq!(scaled.landmarks.unwrap(), vec![(60.0, 75.0), (100.0, 75.0)]);
        assert_eq!(scaled.confidence, face.confidence);
    }

    // The ignored fixture holds local, confirmed same-person examples. Photos
    // and generated biometric data are never committed or uploaded.
    #[test]
    #[ignore = "requires LAP_FACE_EVAL_FIXTURE and downloaded models"]
    fn evaluate_original_face_detail() {
        let fixture_path = std::env::var("LAP_FACE_EVAL_FIXTURE").unwrap();
        let fixture: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&fixture_path).unwrap()).unwrap();
        let mut engine = FaceEngine::new();
        engine
            .load_models_from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/models"))
            .unwrap();
        if let Ok(model_path) = std::env::var("LAP_FACE_EVAL_EMBEDDING_MODEL") {
            engine.embedding_model = Some(
                Session::builder()
                    .unwrap()
                    .with_optimization_level(GraphOptimizationLevel::Level3)
                    .unwrap()
                    .with_intra_threads(4)
                    .unwrap()
                    .commit_from_file(model_path)
                    .unwrap(),
            );
        }
        let mut examples = Vec::new();
        for example in fixture["examples"].as_array().unwrap() {
            let original = load_local_face_original(example["file_path"].as_str().unwrap())
                .expect("Evaluation requires a readable local original");
            let thumbnail = std::fs::read(example["thumbnail_path"].as_str().unwrap()).unwrap();
            let (faces, (width, height)) = engine
                .process_image_from_bytes(&thumbnail, Some(example["file_path"].as_str().unwrap()))
                .unwrap();
            let expected: FaceBox = serde_json::from_value(example["bbox"].clone()).unwrap();
            let expected = expected.scaled(
                width as f32 / example["width"].as_f64().unwrap() as f32,
                height as f32 / example["height"].as_f64().unwrap() as f32,
            );
            let best = faces
                .iter()
                .max_by(|a, b| {
                    engine
                        .iou(&a.bbox, &expected)
                        .total_cmp(&engine.iou(&b.bbox, &expected))
                })
                .unwrap();
            assert!(
                engine.iou(&best.bbox, &expected) > 0.5,
                "Expected face was not detected: {}",
                example["name"]
            );
            if let Ok(preview_dir) = std::env::var("LAP_FACE_EVAL_PREVIEWS") {
                let preview_dir = Path::new(&preview_dir);
                std::fs::create_dir_all(preview_dir).unwrap();
                let scaled = best.bbox.scaled(
                    original.width() as f32 / width as f32,
                    original.height() as f32 / height as f32,
                );
                let refined = engine.refine_face(&original, &scaled).unwrap_or(scaled);
                let aligned = t_face_align::align_face(
                    &original.to_rgb8(),
                    refined.landmarks.as_deref().unwrap(),
                )
                .unwrap();
                aligned
                    .save(preview_dir.join(format!("{}.png", examples.len())))
                    .unwrap();
            }
            examples.push(serde_json::json!({
                "name": example["name"], "file_id": example["file_id"],
                "source_dimensions": [original.width(), original.height()],
                "old_embedding": example["embedding"], "embedding": best.embedding,
                "other_embeddings": faces.iter().filter(|face| !std::ptr::eq(*face, best))
                    .map(|face| face.embedding.clone()).collect::<Vec<_>>(),
            }));
        }
        let output = std::env::var("LAP_FACE_EVAL_OUTPUT").unwrap();
        std::fs::write(output, serde_json::to_vec_pretty(&examples).unwrap()).unwrap();
        println!(
            "Evaluated {} confirmed same-person examples",
            examples.len()
        );
    }
}

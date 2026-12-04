//! Five-point alignment and input preparation for the bundled InsightFace models.
use image::{Rgb, RgbImage};
use ndarray::Array4;

pub(crate) const FACE_SIZE: u32 = 112;

// InsightFace's ArcFace 112px template: eyes, nose, then mouth corners.
// https://github.com/deepinsight/insightface/blob/master/python-package/insightface/utils/face_align.py
const TEMPLATE: [(f64, f64); 5] = [
    (38.2946, 51.6963),
    (73.5318, 51.5014),
    (56.0252, 71.7366),
    (41.5493, 92.3655),
    (70.7299, 92.2041),
];

/// SCRFD predicts five (x, y) offsets from each stride-scaled anchor center.
pub(crate) fn decode_landmarks(
    offsets: &[f32],
    center: (f32, f32),
    stride: f32,
    inverse_scale: (f32, f32),
) -> Option<[(f32, f32); 5]> {
    if offsets.len() != 10 {
        return None;
    }
    let points = std::array::from_fn(|i| {
        (
            (center.0 + offsets[i * 2] * stride) * inverse_scale.0,
            (center.1 + offsets[i * 2 + 1] * stride) * inverse_scale.1,
        )
    });
    points
        .iter()
        .all(|(x, y)| x.is_finite() && y.is_finite())
        .then_some(points)
}

/// Both models consume RGB NCHW tensors. Black padding is normalized too.
pub(crate) fn rgb_input(image: &RgbImage, side: u32, std: f32) -> Array4<f32> {
    assert!(image.width() <= side && image.height() <= side);
    let side = side as usize;
    let area = side * side;
    let mut input = Array4::from_elem((1, 3, side, side), -127.5 / std);
    let data = input.as_slice_mut().expect("contiguous model input");
    for (x, y, pixel) in image.enumerate_pixels() {
        let index = y as usize * side + x as usize;
        for channel in 0..3 {
            data[channel * area + index] = (pixel[channel] as f32 - 127.5) / std;
        }
    }
    input
}

struct Similarity {
    // x' = a*x - b*y + tx; y' = b*x + a*y + ty.
    a: f64,
    b: f64,
    tx: f64,
    ty: f64,
}

fn estimate_similarity(points: &[(f32, f32)]) -> Result<Similarity, String> {
    if points.len() != 5 || points.iter().any(|(x, y)| !x.is_finite() || !y.is_finite()) {
        return Err("Face alignment requires five finite landmarks".into());
    }
    let source_mean = points.iter().fold((0.0, 0.0), |(x, y), p| {
        (x + p.0 as f64 / 5.0, y + p.1 as f64 / 5.0)
    });
    let target_mean = TEMPLATE
        .iter()
        .fold((0.0, 0.0), |(x, y), p| (x + p.0 / 5.0, y + p.1 / 5.0));
    let (mut variance, mut real, mut imaginary) = (0.0, 0.0, 0.0);
    for (source, target) in points.iter().zip(TEMPLATE) {
        let (x, y) = (
            source.0 as f64 - source_mean.0,
            source.1 as f64 - source_mean.1,
        );
        let (u, v) = (target.0 - target_mean.0, target.1 - target_mean.1);
        variance += x * x + y * y;
        real += x * u + y * v;
        imaginary += x * v - y * u;
    }
    if variance <= f64::EPSILON {
        return Err("Cannot align coincident face landmarks".into());
    }
    // Least-squares rotation + uniform scale, without reflection or distortion.
    let a = real / variance;
    let b = imaginary / variance;
    if !a.is_finite() || !b.is_finite() || a * a + b * b <= f64::EPSILON {
        return Err("Cannot estimate face alignment".into());
    }
    Ok(Similarity {
        a,
        b,
        tx: target_mean.0 - a * source_mean.0 + b * source_mean.1,
        ty: target_mean.1 - b * source_mean.0 - a * source_mean.1,
    })
}

fn sample_bilinear(image: &RgbImage, x: f64, y: f64) -> Rgb<u8> {
    if x <= -1.0 || y <= -1.0 || x >= image.width() as f64 || y >= image.height() as f64 {
        return Rgb([0; 3]);
    }
    let x0 = x.floor() as i64;
    let y0 = y.floor() as i64;
    let dx = x - x0 as f64;
    let dy = y - y0 as f64;
    let mut result = [0.0; 3];
    for (px, py, weight) in [
        (x0, y0, (1.0 - dx) * (1.0 - dy)),
        (x0 + 1, y0, dx * (1.0 - dy)),
        (x0, y0 + 1, (1.0 - dx) * dy),
        (x0 + 1, y0 + 1, dx * dy),
    ] {
        if px >= 0 && py >= 0 && px < image.width() as i64 && py < image.height() as i64 {
            let pixel = image.get_pixel(px as u32, py as u32);
            for channel in 0..3 {
                result[channel] += pixel[channel] as f64 * weight;
            }
        }
    }
    Rgb(result.map(|value| value.round().clamp(0.0, 255.0) as u8))
}

pub(crate) fn align_face(image: &RgbImage, landmarks: &[(f32, f32)]) -> Result<RgbImage, String> {
    let transform = estimate_similarity(landmarks)?;
    let determinant = transform.a * transform.a + transform.b * transform.b;
    // Inverse-map output pixels, matching warpAffine's black-border convention.
    Ok(RgbImage::from_fn(FACE_SIZE, FACE_SIZE, |x, y| {
        let u = x as f64 - transform.tx;
        let v = y as f64 - transform.ty;
        let source_x = (transform.a * u + transform.b * v) / determinant;
        let source_y = (-transform.b * u + transform.a * v) / determinant;
        sample_bilinear(image, source_x, source_y)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn template() -> Vec<(f32, f32)> {
        TEMPLATE
            .iter()
            .map(|&(x, y)| (x as f32, y as f32))
            .collect()
    }

    #[test]
    fn decodes_scrfd_landmarks_in_original_image_coordinates() {
        let points = decode_landmarks(
            &[-1.0, -2.0, 1.0, -2.0, 0.0, 0.0, -0.5, 2.0, 0.5, 2.0],
            (64.0, 32.0),
            8.0,
            (2.0, 3.0),
        )
        .unwrap();
        assert_eq!(
            points,
            [
                (112.0, 48.0),
                (144.0, 48.0),
                (128.0, 96.0),
                (120.0, 144.0),
                (136.0, 144.0)
            ]
        );
        assert!(decode_landmarks(&[0.0; 9], (0.0, 0.0), 8.0, (1.0, 1.0)).is_none());
        assert!(decode_landmarks(&[f32::NAN; 10], (0.0, 0.0), 8.0, (1.0, 1.0)).is_none());
    }

    #[test]
    fn model_input_keeps_rgb_order_and_normalizes_black_padding() {
        let image = RgbImage::from_pixel(1, 1, Rgb([255, 127, 0]));
        let input = rgb_input(&image, 2, 128.0);
        assert_eq!(input.shape(), &[1, 3, 2, 2]);
        assert_eq!(input[[0, 0, 0, 0]], 127.5 / 128.0);
        assert_eq!(input[[0, 1, 0, 0]], -0.5 / 128.0);
        assert_eq!(input[[0, 2, 0, 0]], -127.5 / 128.0);
        for channel in 0..3 {
            assert_eq!(input[[0, channel, 1, 1]], -127.5 / 128.0);
        }
        let embedding_input = rgb_input(&image, 1, 127.5);
        assert_eq!(embedding_input[[0, 0, 0, 0]], 1.0);
        assert_eq!(embedding_input[[0, 2, 0, 0]], -1.0);
    }

    #[test]
    fn fits_identity_translation_scale_and_rotation_without_reflection() {
        for (scale, angle, tx, ty) in [
            (1.0, 0.0_f64, 0.0, 0.0),
            (1.7, 0.4, 33.0, -13.0),
            (0.6, -0.7, -4.0, 20.0),
        ] {
            let points: Vec<_> = TEMPLATE
                .iter()
                .map(|&(x, y)| {
                    (
                        (scale * (angle.cos() * x - angle.sin() * y) + tx) as f32,
                        (scale * (angle.sin() * x + angle.cos() * y) + ty) as f32,
                    )
                })
                .collect();
            let transform = estimate_similarity(&points).unwrap();
            for ((x, y), (u, v)) in points.iter().zip(TEMPLATE) {
                let actual_x = transform.a * *x as f64 - transform.b * *y as f64 + transform.tx;
                let actual_y = transform.b * *x as f64 + transform.a * *y as f64 + transform.ty;
                assert!((actual_x - u).abs() < 0.0001);
                assert!((actual_y - v).abs() < 0.0001);
            }
        }
    }

    #[test]
    fn alignment_preserves_an_already_aligned_image() {
        let image = RgbImage::from_fn(112, 112, |x, y| Rgb([x as u8, y as u8, (x + y) as u8]));
        assert_eq!(align_face(&image, &template()).unwrap(), image);
    }

    #[test]
    fn warp_uses_the_inverse_transform_for_rotated_faces() {
        let image = RgbImage::from_fn(200, 200, |x, y| Rgb([x as u8, y as u8, 17]));
        let landmarks: Vec<_> = TEMPLATE
            .iter()
            .map(|&(x, y)| ((150.0 - y) as f32, (x + 20.0) as f32))
            .collect();
        let aligned = align_face(&image, &landmarks).unwrap();
        assert_eq!(aligned.dimensions(), (112, 112));
        assert_eq!(*aligned.get_pixel(40, 50), Rgb([100, 60, 17]));
        assert_eq!(*aligned.get_pixel(80, 90), Rgb([60, 100, 17]));
    }

    #[test]
    fn bilinear_sampling_blends_subpixels_and_black_borders() {
        let image = RgbImage::from_fn(2, 2, |x, y| Rgb([(x * 100) as u8, (y * 200) as u8, 80]));
        assert_eq!(sample_bilinear(&image, 0.5, 0.5), Rgb([50, 100, 80]));
        assert_eq!(sample_bilinear(&image, -0.5, 0.0), Rgb([0, 0, 40]));
        assert_eq!(sample_bilinear(&image, 2.0, 0.0), Rgb([0, 0, 0]));
    }

    #[test]
    fn alignment_rejects_missing_nonfinite_and_coincident_landmarks() {
        assert!(estimate_similarity(&[]).is_err());
        assert!(estimate_similarity(&[(0.0, 0.0); 5]).is_err());
        let mut points = template();
        points[2].0 = f32::INFINITY;
        assert!(estimate_similarity(&points).is_err());
    }
}

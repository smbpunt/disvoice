//! What a theme lays over its blobs or under them, on whole screen pixels:
//! strokes of the grid and of the lines, horizon, vignette, and the place of
//! the background image (F496, F502). None of it moves.

use disvoice_theme::Color;

use super::{BlobRect, channels, to_byte};

/// Texels of the vignette on each side: stretched over the window, whatever
/// its shape.
const VIGNETTE_SIDE: u32 = 128;
/// Distance to the center, from 0 to 1 in the corners, where the vignette
/// starts.
const VIGNETTE_START: f32 = 0.45;

/// Thickness of a stroke of one point, in points: a whole number of screen
/// pixels, one at least.
pub fn stroke_width(scale: f32) -> f32 {
    scale.round().max(1.0) / scale
}

/// Places of the strokes `step` points apart over `length` points, from the
/// edge, each on a whole screen pixel: they would otherwise be one or two
/// pixels thick depending on where they fall.
pub fn strokes(length: f32, step: f32, scale: f32) -> impl Iterator<Item = f32> {
    // A window has a few thousand points at most.
    let count = (length / step).ceil().max(0.0) as u32;
    (0..count).map(move |rank| (rank as f32 * step * scale).round() / scale)
}

/// Image of a vignette, ready to stretch over the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VignetteImage {
    /// Texels on each side.
    pub side: u32,
    /// BGRA pixels with straight alpha, row by row.
    pub bgra: Vec<u8>,
}

/// Vignette of this color: nothing in the middle, the whole color in the
/// corners. `None` at 0 %.
pub fn vignette_image(color: Color) -> Option<VignetteImage> {
    if color.opacity.get() == 0 {
        return None;
    }
    let [r, g, b] = channels(color.rgb).map(to_byte);
    let from_center = |texel: u32| {
        let place = (texel as f32 + 0.5) / VIGNETTE_SIDE as f32;
        2.0 * place - 1.0
    };
    let mut bgra = Vec::with_capacity((VIGNETTE_SIDE * VIGNETTE_SIDE * 4) as usize);
    for row in 0..VIGNETTE_SIDE {
        for column in 0..VIGNETTE_SIDE {
            let away = from_center(column).hypot(from_center(row)) / 2.0_f32.sqrt();
            let part = ((away - VIGNETTE_START) / (1.0 - VIGNETTE_START)).clamp(0.0, 1.0);
            let smooth = part * part * (3.0 - 2.0 * part);
            bgra.extend([b, g, r, to_byte(color.opacity.fraction() * smooth)]);
        }
    }
    Some(VignetteImage {
        side: VIGNETTE_SIDE,
        bgra,
    })
}

/// Place of an image of `image` pixels that covers a window of `window` points
/// without being distorted, its middle in the middle. It goes past each edge
/// by half a texel, as the atlas of GPUI has no margin, and by a point, as
/// GPUI moves an image to whole pixels.
pub fn cover(image: (u32, u32), window: (f32, f32)) -> BlobRect {
    let texels = |side: u32| (side.max(1) as f32, side.max(2) as f32 - 1.0);
    let ((width, inner_width), (height, inner_height)) = (texels(image.0), texels(image.1));
    let ratio = ((window.0 + 2.0) / inner_width).max((window.1 + 2.0) / inner_height);
    let (width, height) = (width * ratio, height * ratio);
    BlobRect {
        x: (window.0 - width) / 2.0,
        y: (window.1 - height) / 2.0,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use disvoice_theme::BuiltIn;

    use super::*;

    const SCALES: [f32; 5] = [1.0, 1.25, 1.5, 1.75, 2.0];

    #[test]
    fn strokes_are_on_whole_pixels_from_edge_to_edge() {
        for scale in SCALES {
            let width = stroke_width(scale) * scale;
            assert!(width >= 1.0 && (width - width.round()).abs() < 1e-4);
            for step in [4.0, 7.0, 48.0, 200.0] {
                let places: Vec<f32> = strokes(900.0, step, scale).collect();
                assert_eq!(places[0], 0.0);
                for (rank, place) in places.iter().enumerate() {
                    let pixel = place * scale;
                    assert!((pixel - pixel.round()).abs() < 1e-2, "×{scale} {place}");
                    assert!((place - rank as f32 * step).abs() <= 0.5);
                }
                let last = places.last().unwrap();
                assert!(*last < 900.5 && last + step >= 899.5, "×{scale} {step}");
            }
        }
        assert_eq!(strokes(0.0, 4.0, 2.0).count(), 0);
    }

    #[test]
    fn a_vignette_darkens_the_edges_only() {
        let color = |theme: BuiltIn| theme.theme().unwrap().backdrop.vignette;
        let image = vignette_image(color(BuiltIn::BlackAndRed)).unwrap();
        let side = image.side as usize;
        assert_eq!(image.bgra.len(), side * side * 4);
        let alpha = |x: usize, y: usize| image.bgra[(y * side + x) * 4 + 3];
        assert_eq!(alpha(side / 2, side / 2), 0);
        let corners = [(0, 0), (side - 1, 0), (0, side - 1), (side - 1, side - 1)];
        for (x, y) in corners {
            // 45 %, never more: the contrast is computed on it (F492).
            assert!((112..=115).contains(&alpha(x, y)), "{}", alpha(x, y));
        }
        let row: Vec<u8> = (0..=side / 2).map(|x| alpha(x, x)).collect();
        assert!(row.is_sorted_by(|a, b| a >= b), "{row:?}");
        for none in [BuiltIn::Light, BuiltIn::Dark, BuiltIn::Neon] {
            assert_eq!(vignette_image(color(none)), None, "{none:?}");
        }
    }

    /// F502: the image covers the whole window, moved to whole pixels or not,
    /// keeps its proportions, and is as small as it can be.
    #[test]
    fn an_image_covers_the_window_without_distortion() {
        let images = [(2_560, 1_440), (1_920, 1_920), (1_440, 2_560), (640, 3)];
        for image in images {
            for window in [(860.0, 600.0), (1_440.5, 900.25), (3_840.0, 2_160.0)] {
                let at = cover(image, window);
                let ratio = at.width / image.0 as f32;
                let down = at.height / image.1 as f32;
                assert!((ratio - down).abs() < 1e-3 * ratio, "{image:?} {window:?}");
                let past = 1.0 + ratio / 2.0 - 1e-2;
                assert!(at.x <= -past && at.y <= -past, "{image:?} {at:?}");
                assert!(at.x + at.width >= window.0 + past, "{image:?} {at:?}");
                assert!(at.y + at.height >= window.1 + past, "{image:?} {at:?}");
                let tight = (at.x + past).abs().min((at.y + past).abs());
                assert!(tight < 0.05, "{image:?} {window:?} {at:?}");
            }
        }
        // A single pixel still gives a place that covers.
        let one = cover((1, 1), (860.0, 600.0));
        assert!(one.x < 0.0 && one.y < 0.0 && one.width.is_finite());
    }
}

//! The two background blobs: elliptical gradients with three stops
//! (`radial-gradient(closest-side, …)` of the mockup), blurred
//! (`filter: blur(30px)`), half opaque in dark. Positions and
//! colors of the mockup's `Main` screen.

use super::{Appearance, channels, to_byte};

/// Points per texel of the blobs: the interface stretches them.
pub const BLOB_STEP: f32 = 8.0;
/// Standard deviation of the blur, in points (`blur(30px)`).
const BLUR_SIGMA: f32 = 30.0;
/// Margin around a blob, so that its blur is not cut off (3 σ).
const BLUR_MARGIN: f32 = 3.0 * BLUR_SIGMA;

/// Window edge a blob is attached to, and its distance.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Anchor {
    /// Distances to the top edge and the right edge (negative: outside the window).
    TopRight { top: f32, right: f32 },
    /// Distances to the bottom edge and the left edge.
    BottomLeft { bottom: f32, left: f32 },
}

/// Stop of a gradient: position (0 at the center, 1 at the edge), color
/// `0xRRGGBB` and opacity.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stop {
    at: f32,
    color: u32,
    alpha: f32,
}

/// A blob of the mockup.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Blob {
    anchor: Anchor,
    width: f32,
    height: f32,
    stops: [Stop; 3],
}

/// Coral at the top right, periwinkle at the bottom left (F157).
const BLOBS: [Blob; 2] = [
    Blob {
        anchor: Anchor::TopRight {
            top: -260.0,
            right: -180.0,
        },
        width: 980.0,
        height: 720.0,
        stops: [
            Stop {
                at: 0.0,
                color: 0xF08060,
                alpha: 0.75,
            },
            Stop {
                at: 0.55,
                color: 0xF6A88C,
                alpha: 0.45,
            },
            Stop {
                at: 1.0,
                color: 0xF6A88C,
                alpha: 0.0,
            },
        ],
    },
    Blob {
        anchor: Anchor::BottomLeft {
            bottom: -200.0,
            left: -260.0,
        },
        width: 1000.0,
        height: 640.0,
        stops: [
            Stop {
                at: 0.0,
                color: 0x96A5E6,
                alpha: 0.6,
            },
            Stop {
                at: 0.6,
                color: 0xBEC8F0,
                alpha: 0.35,
            },
            Stop {
                at: 1.0,
                color: 0xBEC8F0,
                alpha: 0.0,
            },
        ],
    },
];

/// Rectangle in points, relative to the top left corner of the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlobRect {
    /// Bord gauche.
    pub x: f32,
    /// Bord haut.
    pub y: f32,
    /// Largeur.
    pub width: f32,
    /// Hauteur.
    pub height: f32,
}

/// Image of a blob, ready to stretch.
#[derive(Debug, Clone, PartialEq)]
pub struct BlobImage {
    /// Texels en largeur.
    pub width: u32,
    /// Texels en hauteur.
    pub height: u32,
    /// BGRA pixels with straight alpha, row by row.
    pub bgra: Vec<u8>,
    blob: Blob,
}

impl BlobImage {
    /// Rectangle of the whole image for a window of `width` × `height`
    /// points: the blob and its blur margin, one texel every
    /// [`BLOB_STEP`] points.
    pub fn rect(&self, width: f32, height: f32) -> BlobRect {
        let (x, y) = match self.blob.anchor {
            Anchor::TopRight { top, right } => (width - right - self.blob.width, top),
            Anchor::BottomLeft { bottom, left } => (left, height - bottom - self.blob.height),
        };
        BlobRect {
            x: x - BLUR_MARGIN,
            y: y - BLUR_MARGIN,
            width: self.width as f32 * BLOB_STEP,
            height: self.height as f32 * BLOB_STEP,
        }
    }

    /// Part to show of [`Self::rect`], pulled in by half a texel: GPUI's atlas
    /// has no margin, and the edge of a stretched image would otherwise take
    /// the color of its neighbor.
    pub fn content(&self, width: f32, height: f32) -> BlobRect {
        let rect = self.rect(width, height);
        let half = BLOB_STEP / 2.0;
        BlobRect {
            x: rect.x + half,
            y: rect.y + half,
            width: rect.width - BLOB_STEP,
            height: rect.height - BLOB_STEP,
        }
    }
}

/// Images of the two blobs for an appearance.
pub fn blob_images(appearance: Appearance) -> Vec<BlobImage> {
    BLOBS
        .iter()
        .map(|blob| blob_image(*blob, appearance))
        .collect()
}

/// Opacity of the blobs: 0.5 in dark (`opacity: .5` of the mockup).
fn opacity(appearance: Appearance) -> f32 {
    match appearance {
        Appearance::Light => 1.0,
        Appearance::Dark => 0.5,
    }
}

fn blob_image(blob: Blob, appearance: Appearance) -> BlobImage {
    let width = ((blob.width + 2.0 * BLUR_MARGIN) / BLOB_STEP).ceil() as usize;
    let height = ((blob.height + 2.0 * BLUR_MARGIN) / BLOB_STEP).ceil() as usize;
    let mut texels = gradient(&blob, width, height);
    blur(&mut texels, width, height, BLUR_SIGMA / BLOB_STEP);
    let opacity = opacity(appearance);
    let fallback = channels(blob.stops[1].color);
    let mut bgra = Vec::with_capacity(texels.len() * 4);
    for [r, g, b, a] in texels {
        let a = a * opacity;
        // Straight alpha: color divided by the opacity (premultiplied by the
        // gradient and the blur), that of the second stop where there is nothing.
        let rgb = if a > 1.0 / 512.0 {
            [r, g, b].map(|c| c * opacity / a)
        } else {
            fallback
        };
        bgra.extend_from_slice(&[
            to_byte(rgb[2]),
            to_byte(rgb[1]),
            to_byte(rgb[0]),
            to_byte(a),
        ]);
    }
    BlobImage {
        width: width as u32,
        height: height as u32,
        bgra,
        blob,
    }
}

/// Elliptical gradient, premultiplied, at the center of each texel.
fn gradient(blob: &Blob, width: usize, height: usize) -> Vec<[f32; 4]> {
    let (rx, ry) = (blob.width / 2.0, blob.height / 2.0);
    let mut texels = Vec::with_capacity(width * height);
    for j in 0..height {
        let y = -BLUR_MARGIN + (j as f32 + 0.5) * BLOB_STEP - ry;
        for i in 0..width {
            let x = -BLUR_MARGIN + (i as f32 + 0.5) * BLOB_STEP - rx;
            let t = ((x / rx).powi(2) + (y / ry).powi(2)).sqrt();
            texels.push(premultiplied(&blob.stops, t));
        }
    }
    texels
}

/// Premultiplied color of the gradient at distance `t` from the center.
fn premultiplied(stops: &[Stop; 3], t: f32) -> [f32; 4] {
    let [first, middle, last] = stops;
    let (from, to) = if t <= middle.at {
        (first, middle)
    } else if t < last.at {
        (middle, last)
    } else {
        return [0.0; 4];
    };
    let f = (t - from.at) / (to.at - from.at);
    let premultiply = |stop: &Stop| {
        let [r, g, b] = channels(stop.color);
        [r * stop.alpha, g * stop.alpha, b * stop.alpha, stop.alpha]
    };
    let (a, b) = (premultiply(from), premultiply(to));
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * f)
}

/// Separable Gaussian blur, transparent edges.
fn blur(texels: &mut [[f32; 4]], width: usize, height: usize, sigma: f32) {
    let radius = (3.0 * sigma).ceil() as isize;
    let weights: Vec<f32> = (-radius..=radius)
        .map(|k| (-((k * k) as f32) / (2.0 * sigma * sigma)).exp())
        .collect();
    let total: f32 = weights.iter().sum();
    let kernel: Vec<f32> = weights.iter().map(|w| w / total).collect();
    let mut pass = vec![[0.0f32; 4]; texels.len()];
    blur_pass(texels, &mut pass, (width, height), &kernel, (1, 0));
    blur_pass(&pass, texels, (width, height), &kernel, (0, 1));
}

/// One pass of the blur, in direction `(dx, dy)`.
fn blur_pass(
    source: &[[f32; 4]],
    target: &mut [[f32; 4]],
    (width, height): (usize, usize),
    kernel: &[f32],
    (dx, dy): (isize, isize),
) {
    let radius = (kernel.len() / 2) as isize;
    for j in 0..height {
        for i in 0..width {
            let mut sum = [0.0f32; 4];
            for (k, weight) in kernel.iter().enumerate() {
                let offset = k as isize - radius;
                let (x, y) = (i as isize + offset * dx, j as isize + offset * dy);
                if x < 0 || y < 0 || x >= width as isize || y >= height as isize {
                    continue;
                }
                let texel = source[y as usize * width + x as usize];
                for c in 0..4 {
                    sum[c] += texel[c] * weight;
                }
            }
            target[j * width + i] = sum;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Color (R, G, B) and opacity of the texel covering the point `(x, y)`
    /// of the window.
    fn texel_at(image: &BlobImage, window: (f32, f32), x: f32, y: f32) -> ([u8; 3], u8) {
        let rect = image.rect(window.0, window.1);
        let i = ((x - rect.x) / BLOB_STEP) as usize;
        let j = ((y - rect.y) / BLOB_STEP) as usize;
        let at = (j * image.width as usize + i) * 4;
        let p = &image.bgra[at..at + 4];
        ([p[2], p[1], p[0]], p[3])
    }

    #[test]
    fn blobs_sit_where_the_mockup_puts_them() {
        let [coral, periwinkle] =
            <[BlobImage; 2]>::try_from(blob_images(Appearance::Light)).expect("deux taches");
        // 1440 × 900 window: coral at 180 points from the right edge (outside
        // the window), 260 above; periwinkle at 260 to the left, 200 below.
        let rect = coral.rect(1440.0, 900.0);
        assert_eq!(rect.x + BLUR_MARGIN, 1440.0 + 180.0 - 980.0);
        assert_eq!(rect.y + BLUR_MARGIN, -260.0);
        let rect = periwinkle.rect(1440.0, 900.0);
        assert_eq!(rect.x + BLUR_MARGIN, -260.0);
        assert_eq!(rect.y + BLUR_MARGIN, 900.0 + 200.0 - 640.0);
        // The window size moves the blobs without changing the image.
        let wide = coral.rect(2560.0, 1440.0);
        assert_eq!(wide.width, coral.rect(1440.0, 900.0).width);
        assert!(rect.width >= 1000.0 + 2.0 * BLUR_MARGIN);
    }

    #[test]
    fn blob_centres_have_the_mockup_colours() {
        let window = (1440.0, 900.0);
        let centres = [
            (1440.0 + 180.0 - 490.0, -260.0 + 360.0),
            (-260.0 + 500.0, 900.0 + 200.0 - 320.0),
        ];
        let expected = [([0xF0, 0x80, 0x60], 0.75), ([0x96, 0xA5, 0xE6], 0.6)];
        for (appearance, opacity) in [(Appearance::Light, 1.0), (Appearance::Dark, 0.5)] {
            let images = blob_images(appearance);
            for ((image, (x, y)), (color, alpha)) in images.iter().zip(centres).zip(expected) {
                let (rgb, a) = texel_at(image, window, x, y);
                for (got, want) in rgb.iter().zip(color) {
                    assert!(got.abs_diff(want) <= 6, "{appearance:?} {rgb:?} {color:?}");
                }
                // The blur lowers the center a little: 8% difference at most.
                let want = alpha * opacity * 255.0;
                assert!(
                    (f32::from(a) - want).abs() <= want * 0.08,
                    "{appearance:?} {a} {want}"
                );
            }
        }
    }

    #[test]
    fn blob_edges_are_transparent() {
        for image in blob_images(Appearance::Light) {
            let (w, h) = (image.width as usize, image.height as usize);
            let alpha = |i: usize, j: usize| image.bgra[(j * w + i) * 4 + 3];
            for i in 0..w {
                assert!(alpha(i, 0) <= 1 && alpha(i, h - 1) <= 1);
            }
            for j in 0..h {
                assert!(alpha(0, j) <= 1 && alpha(w - 1, j) <= 1);
            }
        }
    }

    #[test]
    fn content_is_inset_by_half_a_texel() {
        let images = blob_images(Appearance::Dark);
        let rect = images[0].rect(1000.0, 800.0);
        let content = images[0].content(1000.0, 800.0);
        assert_eq!(content.x - rect.x, BLOB_STEP / 2.0);
        assert_eq!(content.y - rect.y, BLOB_STEP / 2.0);
        assert_eq!(rect.width - content.width, BLOB_STEP);
        assert_eq!(rect.height - content.height, BLOB_STEP);
    }
}

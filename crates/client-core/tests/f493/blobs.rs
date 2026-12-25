//! Frozen copy of `app/backdrop/blobs.rs` as it was before the themes became
//! files (F493), its tests left out. Never to be updated.
//!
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

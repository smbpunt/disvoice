//! Grain tile: the mockup's `feTurbulence` (`fractalNoise`,
//! frequency 0.85 per point, three octaves, desaturated), approximated by a
//! periodic gradient noise, laid in `multiply` ([`Grain::Light`]) or in
//! `soft-light` ([`Grain::Dark`]) at 0.22 opacity.
//!
//! As in a browser, the noise is computed in linear RGB
//! (`color-interpolation-filters`) then its gray goes to sRGB before being
//! blended: that is what the prototype did not do (grain too strong
//! in light, too weak in dark).

use disvoice_theme::{Grain, Rgb};

use super::{channels, to_byte};

/// Side of the tile, in screen pixels.
pub const TILE: usize = 256;
/// Opacity of the grain in the mockup.
const GRAIN_OPACITY: f32 = 0.22;
/// `baseFrequency` of the `feTurbulence`, per point.
const FREQUENCY: f32 = 0.85;
/// Octaves of the noise (`numOctaves`).
const OCTAVES: u32 = 3;

/// Grain tile, to repeat.
#[derive(Debug, Clone, PartialEq)]
pub struct GrainTile {
    /// Side, in screen pixels.
    pub size: usize,
    /// BGRA pixels with straight alpha: translucent black or white.
    pub bgra: Vec<u8>,
}

/// Grain tile of a theme on its background, for a scale factor (screen
/// pixels per point); `None` without grain.
pub fn grain_tile(grain: Grain, background: Rgb, scale: f32) -> Option<GrainTile> {
    let blend = match grain {
        Grain::None => return None,
        Grain::Light => multiplied,
        Grain::Dark => softened,
    };
    // The darkest component of the background: the red one in the mockup
    // measurement (the grain has only one color for the three components). At 0,
    // soft-light changes nothing: a dark grain does not show.
    let base = channels(background).into_iter().fold(1.0, f32::min);
    let mut bgra = Vec::with_capacity(TILE * TILE * 4);
    for (gray, alpha) in noise(scale) {
        bgra.extend_from_slice(&blend(base, gray, GRAIN_OPACITY * alpha));
    }
    Some(GrainTile { size: TILE, bgra })
}

/// Pixel of a light grain of gray `gray` and opacity `k`, written as a
/// translucent color laid on the background.
/// multiply: c × (1 − k·(1 − g)), i.e. black of opacity k·(1 − g).
fn multiplied(_: f32, gray: f32, k: f32) -> [u8; 4] {
    [0, 0, 0, to_byte(k * (1.0 - gray))]
}

/// The same for a dark grain. soft-light depends on the background: computed
/// on the solid background, which approximates the result on the blobs (one
/// level in 255 at most).
fn softened(base: f32, gray: f32, k: f32) -> [u8; 4] {
    let delta = k * (soft_light(base, gray) - base);
    if delta > 0.0 {
        [255, 255, 255, to_byte(delta / (1.0 - base))]
    } else if delta < 0.0 {
        [0, 0, 0, to_byte(-delta / base)]
    } else {
        // Also on pure black or white, which soft-light leaves as they are.
        [255, 255, 255, 0]
    }
}

/// W3C `soft-light`, for one component.
fn soft_light(backdrop: f32, source: f32) -> f32 {
    if source <= 0.5 {
        backdrop - (1.0 - 2.0 * source) * backdrop * (1.0 - backdrop)
    } else {
        let d = if backdrop <= 0.25 {
            ((16.0 * backdrop - 12.0) * backdrop + 4.0) * backdrop
        } else {
            backdrop.sqrt()
        };
        backdrop + (2.0 * source - 1.0) * (d - backdrop)
    }
}

/// Gray (sRGB) and opacity of the noise for each pixel of the tile, row
/// by row. The frequency is rounded so that the tile repeats.
fn noise(scale: f32) -> impl Iterator<Item = (f32, f32)> {
    let cells = ((TILE as f32 * FREQUENCY / scale.max(0.1)).round() as i32).max(1);
    let frequency = cells as f32 / TILE as f32;
    (0..TILE * TILE).map(move |index| {
        let (x, y) = ((index % TILE) as f32, (index / TILE) as f32);
        let channel = |seed: u32| {
            let sum = fractal(x * frequency, y * frequency, cells, seed);
            ((sum + 1.0) / 2.0).clamp(0.0, 1.0)
        };
        let (r, g, b, a) = (channel(1), channel(2), channel(3), channel(4));
        let linear = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        (to_srgb(linear), a)
    })
}

/// Conversion of a component from linear RGB to sRGB.
fn to_srgb(linear: f32) -> f32 {
    if linear <= 0.003_130_8 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

/// Fractal sum (`fractalNoise`): each octave doubles the frequency and
/// halves the amplitude.
fn fractal(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    (0..OCTAVES)
        .map(|octave| {
            let factor = (1u32 << octave) as f32;
            let period = period << octave;
            gradient_noise(x * factor, y * factor, period, seed * 8 + octave) / factor
        })
        .sum()
}

/// Gradient noise (Perlin), periodic over `period` cells.
fn gradient_noise(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (ix, iy) = (x0 as i32, y0 as i32);
    let corner = |dx: i32, dy: i32| {
        let [gx, gy] = gradient(ix + dx, iy + dy, period, seed);
        gx * (fx - dx as f32) + gy * (fy - dy as f32)
    };
    let curve = |t: f32| t * t * (3.0 - 2.0 * t);
    let (sx, sy) = (curve(fx), curve(fy));
    let top = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * sx;
    let bottom = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * sx;
    top + (bottom - top) * sy
}

/// Unit gradient of a lattice node, among eight directions.
fn gradient(ix: i32, iy: i32, period: i32, seed: u32) -> [f32; 2] {
    const DIAGONAL: f32 = std::f32::consts::FRAC_1_SQRT_2;
    const DIRECTIONS: [[f32; 2]; 8] = [
        [1.0, 0.0],
        [DIAGONAL, DIAGONAL],
        [0.0, 1.0],
        [-DIAGONAL, DIAGONAL],
        [-1.0, 0.0],
        [-DIAGONAL, -DIAGONAL],
        [0.0, -1.0],
        [DIAGONAL, -DIAGONAL],
    ];
    let x = ix.rem_euclid(period) as u32;
    let y = iy.rem_euclid(period) as u32;
    let mut hash =
        x.wrapping_mul(0x8da6_b343) ^ y.wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(0x5bd1_e995);
    hash ^= hash >> 15;
    DIRECTIONS[(hash & 7) as usize]
}

/// Placed tile: start and side, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TileSpan {
    /// Start, in points.
    pub start: f32,
    /// Side, in points.
    pub length: f32,
}

/// Tiles covering `[start, start + length]` points on an axis, placed
/// from the screen pixels: each starts on a whole pixel and
/// touches the next, without a seam at fractional scales.
pub fn tile_spans(start: f32, length: f32, scale: f32) -> Vec<TileSpan> {
    let scale = scale.max(0.1);
    let first = (start * scale).floor() as i64;
    let end = ((start + length) * scale).ceil() as i64;
    let tile = TILE as i64;
    let count = ((end - first).max(0) + tile - 1) / tile;
    (0..count)
        .map(|index| TileSpan {
            start: (first + index * tile) as f32 / scale,
            length: TILE as f32 / scale,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use disvoice_theme::{BuiltIn, ColorKey};

    use super::*;

    fn background(theme: BuiltIn) -> Rgb {
        theme.theme().unwrap().colors.get(ColorKey::Background).rgb
    }

    fn tile(theme: BuiltIn, scale: f32) -> Option<GrainTile> {
        let grain = theme.theme().unwrap().backdrop.grain;
        grain_tile(grain, background(theme), scale)
    }

    /// Mean and standard deviation of the red component of the solid background under the tile,
    /// blended as the interface would (straight alpha, bytes).
    fn stats(theme: BuiltIn, scale: f32) -> (f32, f32) {
        let tile = tile(theme, scale).unwrap();
        // Red component, that of the measurement (background at 246 in light, 16 in
        // dark).
        let base = f32::from(to_byte(channels(background(theme))[0]));
        let values: Vec<f32> = tile
            .bgra
            .chunks(4)
            .map(|p| {
                let a = f32::from(p[3]) / 255.0;
                (base * (1.0 - a) + f32::from(p[2]) * a).round()
            })
            .collect();
        let mean = values.iter().sum::<f32>() / values.len() as f32;
        let variance = values.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / values.len() as f32;
        (mean, variance.sqrt())
    }

    /// Values measured on the mockup rendered by a browser, area without
    /// a blob: light, mean 238.5 and standard deviation 2.4 on a background at 246;
    /// dark, 17.9 and 0.76 on a background at 16.
    #[test]
    fn grain_matches_the_mockup() {
        for scale in [1.0, 2.0] {
            let (mean, deviation) = stats(BuiltIn::Light, scale);
            assert!((mean - 238.5).abs() <= 0.6, "light ×{scale}: mean {mean}");
            assert!(
                (deviation - 2.4).abs() <= 0.4,
                "light ×{scale}: deviation {deviation}"
            );
            let (mean, deviation) = stats(BuiltIn::Dark, scale);
            assert!((mean - 17.9).abs() <= 0.3, "dark ×{scale}: mean {mean}");
            assert!(
                (deviation - 0.76).abs() <= 0.2,
                "dark ×{scale}: deviation {deviation}"
            );
        }
    }

    #[test]
    fn tile_repeats_without_seam() {
        for scale in [1.0, 1.25, 2.0] {
            let (gray, alpha): (Vec<f32>, Vec<f32>) = noise(scale).unzip();
            let at = |x: usize, y: usize| (gray[y * TILE + x], alpha[y * TILE + x]);
            // The pixel that would follow the right (or bottom) edge is the first of
            // the tile: we compare the edge gap to the inner gap.
            let mut seam = 0.0f32;
            let mut inner = 0.0f32;
            for k in 0..TILE {
                let (a, b) = (at(TILE - 1, k), at(0, k));
                let (c, d) = (at(k, TILE - 1), at(k, 0));
                seam = seam.max((a.0 - b.0).abs()).max((c.0 - d.0).abs());
                inner = inner.max((at(1, k).0 - at(0, k).0).abs());
            }
            assert!(
                seam <= inner * 1.5 + 1e-3,
                "×{scale}: {seam} against {inner}"
            );
            // Periodic noise: left edge and extended right edge equal.
            let cells = ((TILE as f32 * FREQUENCY / scale).round() as i32).max(1);
            let frequency = cells as f32 / TILE as f32;
            for k in [0, 17, 128, 255] {
                let y = k as f32 * frequency;
                let left = fractal(0.0, y, cells, 2);
                let right = fractal(TILE as f32 * frequency, y, cells, 2);
                assert!((left - right).abs() < 1e-4, "×{scale}");
                let top = fractal(y, 0.0, cells, 3);
                let bottom = fractal(y, TILE as f32 * frequency, cells, 3);
                assert!((top - bottom).abs() < 1e-4, "×{scale}");
            }
        }
    }

    #[test]
    fn grain_depends_on_the_scale_only() {
        let light = |scale| tile(BuiltIn::Light, scale).unwrap();
        assert_eq!(light(2.0), light(2.0));
        assert_ne!(light(1.0), light(2.0));
        let dark = tile(BuiltIn::Dark, 1.5).unwrap();
        assert_eq!(dark.bgra.len(), TILE * TILE * 4);
    }

    /// F493: the grain is that of each theme; the three new ones have none.
    #[test]
    fn a_theme_without_grain_has_no_tile() {
        for theme in [BuiltIn::Neon, BuiltIn::BlackAndRed, BuiltIn::LightLines] {
            assert_eq!(tile(theme, 2.0), None, "{theme:?}");
        }
    }

    /// Dark grain on pure black or white: nothing to draw, no division by
    /// zero.
    #[test]
    fn a_dark_grain_leaves_pure_black_and_white_alone() {
        for background in [Rgb::new(0, 0, 0), Rgb::new(255, 255, 255)] {
            let tile = grain_tile(Grain::Dark, background, 2.0).unwrap();
            assert!(tile.bgra.chunks(4).all(|pixel| pixel[3] == 0));
        }
    }

    #[test]
    fn tiles_start_on_whole_screen_pixels_and_touch() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            for (start, length) in [(0.0, 1440.0), (12.3, 901.7), (0.0, 1.0)] {
                let spans = tile_spans(start, length, scale);
                let first = spans.first().expect("at least one tile");
                let last = spans.last().expect("at least one tile");
                assert!(first.start <= start);
                assert!(last.start + last.length >= start + length);
                for pair in spans.windows(2) {
                    let pixels = pair[0].start * scale;
                    assert!((pixels - pixels.round()).abs() < 1e-3, "×{scale}");
                    let end = (pair[0].start + pair[0].length) * scale;
                    assert!((end - pair[1].start * scale).abs() < 1e-3, "×{scale}");
                }
            }
        }
        assert!(tile_spans(0.0, 0.0, 2.0).is_empty());
    }
}

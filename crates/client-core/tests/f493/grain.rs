//! Frozen copy of `app/backdrop/grain.rs` as it was before the themes became
//! files (F493), its tests left out. Never to be updated.
//!
//! Grain tile: the mockup's `feTurbulence` (`fractalNoise`,
//! frequency 0.85 per point, three octaves, desaturated), approximated by a
//! periodic gradient noise, laid in `multiply` (light) or in
//! `soft-light` (dark) at 0.22 opacity.
//!
//! As in a browser, the noise is computed in linear RGB
//! (`color-interpolation-filters`) then its gray goes to sRGB before being
//! blended: that is what the prototype did not do (grain too strong
//! in light, too weak in dark).

use super::{Appearance, base_color, channels, to_byte};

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

/// Grain tile for an appearance and a scale factor (screen pixels
/// per point).
pub fn grain_tile(appearance: Appearance, scale: f32) -> GrainTile {
    // Red component, the darkest of the background: that of the mockup
    // measurement (the grain has only one color for the three components).
    let base = channels(base_color(appearance))[0];
    let mut bgra = Vec::with_capacity(TILE * TILE * 4);
    for (gray, alpha) in noise(scale) {
        bgra.extend_from_slice(&overlay(appearance, base, gray, alpha));
    }
    GrainTile { size: TILE, bgra }
}

/// Pixel of the tile: the blend of the grain over the solid background, written as
/// a translucent color laid on top.
fn overlay(appearance: Appearance, base: f32, gray: f32, alpha: f32) -> [u8; 4] {
    let k = GRAIN_OPACITY * alpha;
    match appearance {
        // multiply: c × (1 − k·(1 − g)), i.e. black of opacity k·(1 − g).
        Appearance::Light => [0, 0, 0, to_byte(k * (1.0 - gray))],
        // soft-light depends on the background: computed on the solid background, which
        // approximates the result on the blobs (one level in 255 at most).
        Appearance::Dark => {
            let delta = k * (soft_light(base, gray) - base);
            if delta >= 0.0 {
                [255, 255, 255, to_byte(delta / (1.0 - base))]
            } else {
                [0, 0, 0, to_byte(-delta / base)]
            }
        }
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

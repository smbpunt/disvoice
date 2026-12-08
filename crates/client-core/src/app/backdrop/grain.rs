//! Tuile de grain : le `feTurbulence` de la maquette (`fractalNoise`,
//! fréquence 0,85 par point, trois octaves, désaturé), approché par un
//! bruit de gradient périodique, posé en `multiply` (clair) ou en
//! `soft-light` (sombre) à 0,22 d'opacité.
//!
//! Comme dans un navigateur, le bruit est calculé en RGB linéaire
//! (`color-interpolation-filters`) puis son gris passe en sRGB avant d'être
//! mélangé : c'est ce que le prototype ne faisait pas (grain trop marqué
//! en clair, trop faible en sombre).

use super::{Appearance, base_color, channels, to_byte};

/// Côté de la tuile, en pixels de l'écran.
pub const TILE: usize = 256;
/// Opacité du grain dans la maquette.
const GRAIN_OPACITY: f32 = 0.22;
/// `baseFrequency` du `feTurbulence`, par point.
const FREQUENCY: f32 = 0.85;
/// Octaves du bruit (`numOctaves`).
const OCTAVES: u32 = 3;

/// Tuile de grain, à répéter.
#[derive(Debug, Clone, PartialEq)]
pub struct GrainTile {
    /// Côté, en pixels de l'écran.
    pub size: usize,
    /// Pixels BGRA à alpha droit : noir ou blanc translucide.
    pub bgra: Vec<u8>,
}

/// Tuile de grain pour une apparence et un facteur d'échelle (pixels de
/// l'écran par point).
pub fn grain_tile(appearance: Appearance, scale: f32) -> GrainTile {
    // Composante rouge, la plus sombre du fond : celle du relevé de la
    // maquette (le grain n'a qu'une couleur pour les trois composantes).
    let base = channels(base_color(appearance))[0];
    let mut bgra = Vec::with_capacity(TILE * TILE * 4);
    for (gray, alpha) in noise(scale) {
        bgra.extend_from_slice(&overlay(appearance, base, gray, alpha));
    }
    GrainTile { size: TILE, bgra }
}

/// Pixel de la tuile : le mélange du grain sur le fond uni, écrit comme
/// une couleur translucide posée par-dessus.
fn overlay(appearance: Appearance, base: f32, gray: f32, alpha: f32) -> [u8; 4] {
    let k = GRAIN_OPACITY * alpha;
    match appearance {
        // multiply : c × (1 − k·(1 − g)), soit du noir d'opacité k·(1 − g).
        Appearance::Light => [0, 0, 0, to_byte(k * (1.0 - gray))],
        // soft-light dépend du fond : calculé sur le fond uni, ce qui
        // approche le résultat sur les taches (un niveau sur 255 au plus).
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

/// `soft-light` du W3C, pour une composante.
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

/// Gris (sRGB) et opacité du bruit pour chaque pixel de la tuile, ligne
/// par ligne. La fréquence est arrondie pour que la tuile se répète.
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

/// Conversion d'une composante du RGB linéaire vers le sRGB.
fn to_srgb(linear: f32) -> f32 {
    if linear <= 0.003_130_8 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

/// Somme fractale (`fractalNoise`) : chaque octave double la fréquence et
/// divise l'amplitude par deux.
fn fractal(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    (0..OCTAVES)
        .map(|octave| {
            let factor = (1u32 << octave) as f32;
            let period = period << octave;
            gradient_noise(x * factor, y * factor, period, seed * 8 + octave) / factor
        })
        .sum()
}

/// Bruit de gradient (Perlin), périodique de `period` cellules.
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

/// Gradient unitaire d'un nœud du réseau, parmi huit directions.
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

/// Tuile placée : début et côté, en points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TileSpan {
    /// Début, en points.
    pub start: f32,
    /// Côté, en points.
    pub length: f32,
}

/// Tuiles qui couvrent `[start, start + length]` points sur un axe, placées
/// à partir des pixels de l'écran : chacune commence sur un pixel entier et
/// touche la suivante, sans couture aux échelles fractionnaires.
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
    use super::*;

    /// Moyenne et écart type de la composante rouge du fond uni sous la tuile,
    /// mélangée comme le ferait l'interface (alpha droit, octets).
    fn stats(appearance: Appearance, scale: f32) -> (f32, f32) {
        let tile = grain_tile(appearance, scale);
        // Composante rouge, celle du relevé (fond à 246 en clair, 16 en
        // sombre).
        let base = f32::from(to_byte(channels(base_color(appearance))[0]));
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

    /// Valeurs relevées sur la maquette rendue par un navigateur, zone sans
    /// tache : clair, moyenne 238,5 et écart type 2,4 sur un fond à 246 ;
    /// sombre, 17,9 et 0,76 sur un fond à 16.
    #[test]
    fn grain_matches_the_mockup() {
        for scale in [1.0, 2.0] {
            let (mean, deviation) = stats(Appearance::Light, scale);
            assert!(
                (mean - 238.5).abs() <= 0.6,
                "clair ×{scale} : moyenne {mean}"
            );
            assert!(
                (deviation - 2.4).abs() <= 0.4,
                "clair ×{scale} : écart {deviation}"
            );
            let (mean, deviation) = stats(Appearance::Dark, scale);
            assert!(
                (mean - 17.9).abs() <= 0.3,
                "sombre ×{scale} : moyenne {mean}"
            );
            assert!(
                (deviation - 0.76).abs() <= 0.2,
                "sombre ×{scale} : écart {deviation}"
            );
        }
    }

    #[test]
    fn tile_repeats_without_seam() {
        for scale in [1.0, 1.25, 2.0] {
            let (gray, alpha): (Vec<f32>, Vec<f32>) = noise(scale).unzip();
            let at = |x: usize, y: usize| (gray[y * TILE + x], alpha[y * TILE + x]);
            // Le pixel qui suivrait le bord droit (ou bas) est le premier de
            // la tuile : on compare l'écart au bord à l'écart intérieur.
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
                "×{scale} : {seam} contre {inner}"
            );
            // Bruit périodique : bord gauche et bord droit prolongé égaux.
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
        assert_eq!(
            grain_tile(Appearance::Light, 2.0),
            grain_tile(Appearance::Light, 2.0)
        );
        assert_ne!(
            grain_tile(Appearance::Light, 1.0),
            grain_tile(Appearance::Light, 2.0)
        );
        assert_eq!(
            grain_tile(Appearance::Dark, 1.5).bgra.len(),
            TILE * TILE * 4
        );
    }

    #[test]
    fn tiles_start_on_whole_screen_pixels_and_touch() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            for (start, length) in [(0.0, 1440.0), (12.3, 901.7), (0.0, 1.0)] {
                let spans = tile_spans(start, length, scale);
                let first = spans.first().expect("au moins une tuile");
                let last = spans.last().expect("au moins une tuile");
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

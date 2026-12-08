//! Calcul des pixels du fond (prototype T43, code jetable).
//!
//! Tout est en sRGB 0..1, comme le mélange des navigateurs. Les taches sont
//! calculées en basse résolution (un texel tous les `step` points logiques),
//! floutées, puis soit étirées par GPUI (piste B), soit rééchantillonnées
//! dans une image entière (piste A). Le grain est une tuile périodique de
//! bruit, en pixels de l'écran.

use image::RgbaImage;

/// Thème de l'essai.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Mode {
    Light,
    Dark,
}

/// Opacité du grain dans la maquette.
pub const GRAIN_OPACITY: f32 = 0.22;
/// `filter: blur(30px)` : écart type du flou, en points logiques.
const BLUR_SIGMA: f32 = 30.0;
/// Marge autour d'une tache pour que le flou ne soit pas coupé (3 σ).
pub const BLUR_MARGIN: f32 = 3.0 * BLUR_SIGMA;
/// `baseFrequency` du `feTurbulence`, par point logique.
const GRAIN_FREQUENCY: f32 = 0.85;

impl Mode {
    /// Couleur de fond (`#F6F5F2` / `#101115`).
    pub fn base(self) -> [f32; 3] {
        match self {
            Mode::Light => srgb(0xF6, 0xF5, 0xF2),
            Mode::Dark => srgb(0x10, 0x11, 0x15),
        }
    }

    /// Opacité des taches (0,5 en sombre).
    pub fn blob_opacity(self) -> f32 {
        match self {
            Mode::Light => 1.0,
            Mode::Dark => 0.5,
        }
    }
}

fn srgb(r: u8, g: u8, b: u8) -> [f32; 3] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
}

/// Bord de la fenêtre auquel une tache est accrochée.
#[derive(Clone, Copy)]
enum Anchor {
    /// `top` et `right` de la maquette.
    TopRight { top: f32, right: f32 },
    /// `bottom` et `left` de la maquette.
    BottomLeft { bottom: f32, left: f32 },
}

/// Une tache : ellipse `radial-gradient(closest-side, …)` à trois arrêts.
#[derive(Clone, Copy)]
pub struct Blob {
    anchor: Anchor,
    width: f32,
    height: f32,
    /// (position, r, g, b, alpha) ; le dernier arrêt est transparent.
    stops: [(f32, [f32; 3], f32); 3],
}

/// Les deux taches de la maquette, corail en haut à droite, pervenche en bas
/// à gauche.
pub const BLOBS: [Blob; 2] = [
    Blob {
        anchor: Anchor::TopRight {
            top: -260.0,
            right: -180.0,
        },
        width: 980.0,
        height: 720.0,
        stops: [
            (0.0, [240.0 / 255.0, 128.0 / 255.0, 96.0 / 255.0], 0.75),
            (0.55, [246.0 / 255.0, 168.0 / 255.0, 140.0 / 255.0], 0.45),
            (1.0, [246.0 / 255.0, 168.0 / 255.0, 140.0 / 255.0], 0.0),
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
            (0.0, [150.0 / 255.0, 165.0 / 255.0, 230.0 / 255.0], 0.6),
            (0.6, [190.0 / 255.0, 200.0 / 255.0, 240.0 / 255.0], 0.35),
            (1.0, [190.0 / 255.0, 200.0 / 255.0, 240.0 / 255.0], 0.0),
        ],
    },
];

impl Blob {
    /// Rectangle de la tache (x, y, largeur, hauteur) pour une fenêtre de
    /// `width` × `height` points logiques.
    pub fn rect(&self, width: f32, height: f32) -> [f32; 4] {
        match self.anchor {
            Anchor::TopRight { top, right } => [
                width + right.abs() - self.width,
                top,
                self.width,
                self.height,
            ],
            Anchor::BottomLeft { bottom, left } => [
                left,
                height + bottom.abs() - self.height,
                self.width,
                self.height,
            ],
        }
    }

    /// Couleur prémultipliée au paramètre `t` du dégradé (0 au centre, 1 au bord).
    fn premultiplied(&self, t: f32) -> [f32; 4] {
        let [s0, s1, s2] = self.stops;
        let (from, to, f) = if t <= s1.0 {
            (s0, s1, t / s1.0)
        } else if t < 1.0 {
            (s1, s2, (t - s1.0) / (s2.0 - s1.0))
        } else {
            return [0.0; 4];
        };
        let pm = |s: (f32, [f32; 3], f32)| [s.1[0] * s.2, s.1[1] * s.2, s.1[2] * s.2, s.2];
        let (a, b) = (pm(from), pm(to));
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * f)
    }

    /// Couleur d'appoint pour les texels presque transparents.
    fn fallback_rgb(&self) -> [f32; 3] {
        self.stops[1].1
    }
}

/// Une tache calculée en basse résolution, floutée, en RGBA prémultiplié.
pub struct BlobLayer {
    /// Coin du premier texel, relatif au coin du rectangle de la tache.
    pub offset: [f32; 2],
    /// Points logiques par texel.
    pub step: f32,
    pub width: usize,
    pub height: usize,
    data: Vec<[f32; 4]>,
    fallback: [f32; 3],
}

/// Calcule une tache : dégradé elliptique, flou gaussien, opacité du thème.
pub fn blob_layer(blob: &Blob, mode: Mode, step: f32) -> BlobLayer {
    let width = ((blob.width + 2.0 * BLUR_MARGIN) / step).ceil() as usize;
    let height = ((blob.height + 2.0 * BLUR_MARGIN) / step).ceil() as usize;
    let (rx, ry) = (blob.width / 2.0, blob.height / 2.0);
    let mut data = vec![[0.0f32; 4]; width * height];
    for j in 0..height {
        let y = -BLUR_MARGIN + (j as f32 + 0.5) * step - ry;
        for i in 0..width {
            let x = -BLUR_MARGIN + (i as f32 + 0.5) * step - rx;
            let t = ((x / rx).powi(2) + (y / ry).powi(2)).sqrt();
            data[j * width + i] = blob.premultiplied(t);
        }
    }
    gaussian_blur(&mut data, width, height, BLUR_SIGMA / step);
    let opacity = mode.blob_opacity();
    for texel in &mut data {
        for c in texel.iter_mut() {
            *c *= opacity;
        }
    }
    BlobLayer {
        offset: [-BLUR_MARGIN, -BLUR_MARGIN],
        step,
        width,
        height,
        data,
        fallback: blob.fallback_rgb(),
    }
}

/// Flou gaussien séparable, bords transparents.
fn gaussian_blur(data: &mut [[f32; 4]], width: usize, height: usize, sigma: f32) {
    let radius = (3.0 * sigma).ceil() as isize;
    let kernel: Vec<f32> = (-radius..=radius)
        .map(|k| (-(k * k) as f32 / (2.0 * sigma * sigma)).exp())
        .collect();
    let total: f32 = kernel.iter().sum();
    let kernel: Vec<f32> = kernel.iter().map(|k| k / total).collect();
    let mut tmp = vec![[0.0f32; 4]; data.len()];
    let pass = |src: &[[f32; 4]], dst: &mut [[f32; 4]], horizontal: bool| {
        for j in 0..height {
            for i in 0..width {
                let mut acc = [0.0f32; 4];
                for (k, w) in kernel.iter().enumerate() {
                    let d = k as isize - radius;
                    let (x, y) = if horizontal {
                        (i as isize + d, j as isize)
                    } else {
                        (i as isize, j as isize + d)
                    };
                    if x < 0 || y < 0 || x >= width as isize || y >= height as isize {
                        continue;
                    }
                    let s = src[y as usize * width + x as usize];
                    for c in 0..4 {
                        acc[c] += s[c] * w;
                    }
                }
                dst[j * width + i] = acc;
            }
        }
    };
    pass(data, &mut tmp, true);
    pass(&tmp, data, false);
}

impl BlobLayer {
    /// Image BGRA en alpha droit, pour un `RenderImage` étiré par GPUI.
    pub fn to_bgra(&self) -> RgbaImage {
        let mut out = Vec::with_capacity(self.data.len() * 4);
        for p in &self.data {
            let a = p[3];
            let rgb = if a > 1.0 / 512.0 {
                [p[0] / a, p[1] / a, p[2] / a]
            } else {
                self.fallback
            };
            out.extend_from_slice(&[to_u8(rgb[2]), to_u8(rgb[1]), to_u8(rgb[0]), to_u8(a)]);
        }
        RgbaImage::from_raw(self.width as u32, self.height as u32, out)
            .unwrap_or_else(|| RgbaImage::new(1, 1))
    }

    /// Échantillon bilinéaire en (x, y) relatif au coin du premier texel.
    #[inline]
    fn sample(&self, x: f32, y: f32) -> [f32; 4] {
        let u = x / self.step - 0.5;
        let v = y / self.step - 0.5;
        let (i0, j0) = (u.floor(), v.floor());
        let (fu, fv) = (u - i0, v - j0);
        let (i0, j0) = (i0 as isize, j0 as isize);
        let get = |i: isize, j: isize| {
            if i < 0 || j < 0 || i >= self.width as isize || j >= self.height as isize {
                [0.0; 4]
            } else {
                self.data[j as usize * self.width + i as usize]
            }
        };
        let (a, b, c, d) = (
            get(i0, j0),
            get(i0 + 1, j0),
            get(i0, j0 + 1),
            get(i0 + 1, j0 + 1),
        );
        std::array::from_fn(|k| {
            let top = a[k] + (b[k] - a[k]) * fu;
            let bottom = c[k] + (d[k] - c[k]) * fu;
            top + (bottom - top) * fv
        })
    }
}

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Tuile de grain : gris `g` et alpha `a` du `feTurbulence` désaturé,
/// approchés par un bruit de valeur fractal à trois octaves, périodique.
pub struct GrainTile {
    pub size: usize,
    gray: Vec<f32>,
    alpha: Vec<f32>,
}

/// Calcule la tuile de grain de `size` pixels de l'écran de côté.
pub fn grain_tile(size: usize, scale: f32) -> GrainTile {
    // Fréquence par pixel de l'écran, arrondie pour que la tuile se répète.
    let cells = ((size as f32 * GRAIN_FREQUENCY / scale).round() as i32).max(1);
    let frequency = cells as f32 / size as f32;
    let mut gray = Vec::with_capacity(size * size);
    let mut alpha = Vec::with_capacity(size * size);
    for y in 0..size {
        for x in 0..size {
            let (fx, fy) = (x as f32 * frequency, y as f32 * frequency);
            let ch = |seed: u32| 0.5 + 0.5 * fractal(fx, fy, cells, seed);
            let (r, g, b, a) = (ch(1), ch(2), ch(3), ch(4));
            gray.push((0.2126 * r + 0.7152 * g + 0.0722 * b).clamp(0.0, 1.0));
            alpha.push(a.clamp(0.0, 1.0));
        }
    }
    GrainTile { size, gray, alpha }
}

fn fractal(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 1.0;
    let mut f = 1.0;
    for octave in 0..3 {
        let p = period * (1 << octave);
        sum += amp * (2.0 * value_noise(x * f, y * f, p, seed * 7 + octave) - 1.0);
        amp *= 0.5;
        f *= 2.0;
    }
    sum / 1.75
}

fn value_noise(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - ix as f32, y - iy as f32);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (sx, sy) = (s(fx), s(fy));
    let l = |dx: i32, dy: i32| lattice(ix + dx, iy + dy, period, seed);
    let top = l(0, 0) + (l(1, 0) - l(0, 0)) * sx;
    let bottom = l(0, 1) + (l(1, 1) - l(0, 1)) * sx;
    top + (bottom - top) * sy
}

fn lattice(ix: i32, iy: i32, period: i32, seed: u32) -> f32 {
    let x = ix.rem_euclid(period) as u32;
    let y = iy.rem_euclid(period) as u32;
    let mut h =
        x.wrapping_mul(0x8da6_b343) ^ y.wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xffff) as f32 / 65535.0
}

/// `soft-light` du W3C, pour un canal.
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

/// Applique le grain au canal `c` d'un pixel, comme la maquette.
#[inline]
fn apply_grain(mode: Mode, c: f32, gray: f32, alpha: f32) -> f32 {
    let k = GRAIN_OPACITY * alpha;
    match mode {
        // multiply : c × (1 − k + k·g)
        Mode::Light => c * (1.0 - k * (1.0 - gray)),
        Mode::Dark => c + k * (soft_light(c, gray) - c),
    }
}

impl GrainTile {
    /// Tuile BGRA en alpha droit pour la piste B : noir ou blanc translucide.
    ///
    /// `multiply` revient exactement à du noir d'alpha k·(1 − g). `soft-light`
    /// dépend du fond : on le calcule sur la couleur de fond unie, ce qui
    /// approche le résultat sur les taches.
    pub fn to_overlay(&self, mode: Mode) -> RgbaImage {
        let base = mode.base();
        let b0 = (base[0] + base[1] + base[2]) / 3.0;
        let mut out = Vec::with_capacity(self.size * self.size * 4);
        for (g, a) in self.gray.iter().zip(&self.alpha) {
            let px = match mode {
                Mode::Light => [0, 0, 0, to_u8(GRAIN_OPACITY * a * (1.0 - g))],
                Mode::Dark => {
                    let delta = apply_grain(mode, b0, *g, *a) - b0;
                    if delta >= 0.0 {
                        [255, 255, 255, to_u8(delta / (1.0 - b0))]
                    } else {
                        [0, 0, 0, to_u8(-delta / b0)]
                    }
                }
            };
            out.extend_from_slice(&px);
        }
        RgbaImage::from_raw(self.size as u32, self.size as u32, out)
            .unwrap_or_else(|| RgbaImage::new(1, 1))
    }
}

/// Image entière du fond (piste A) : fond uni, taches, grain, en BGRA opaque.
///
/// `width` × `height` en points logiques, `scale` pixels par point. Les
/// lignes sont réparties sur `threads` fils.
pub fn whole_image(
    width: f32,
    height: f32,
    scale: f32,
    mode: Mode,
    layers: &[(Blob, BlobLayer)],
    tile: &GrainTile,
    threads: usize,
) -> RgbaImage {
    let pw = (width * scale).round() as usize;
    let ph = (height * scale).round() as usize;
    let mut buf = vec![0u8; pw * ph * 4];
    let base = mode.base();
    // Coin du premier texel de chaque tache, en points logiques.
    let placed: Vec<([f32; 2], &BlobLayer)> = layers
        .iter()
        .map(|(blob, layer)| {
            let r = blob.rect(width, height);
            ([r[0] + layer.offset[0], r[1] + layer.offset[1]], layer)
        })
        .collect();
    let rows_per_chunk = ph.div_ceil(threads.max(1)).max(1);
    std::thread::scope(|scope| {
        for (chunk_index, chunk) in buf.chunks_mut(rows_per_chunk * pw * 4).enumerate() {
            let placed = &placed;
            scope.spawn(move || {
                let first_row = chunk_index * rows_per_chunk;
                for (dy, row) in chunk.chunks_mut(pw * 4).enumerate() {
                    let py = first_row + dy;
                    let y = (py as f32 + 0.5) / scale;
                    let ty = (py % tile.size) * tile.size;
                    for (px, out) in row.chunks_mut(4).enumerate() {
                        let x = (px as f32 + 0.5) / scale;
                        let mut c = base;
                        for (origin, layer) in placed {
                            let (lx, ly) = (x - origin[0], y - origin[1]);
                            if lx < 0.0
                                || ly < 0.0
                                || lx >= layer.width as f32 * layer.step
                                || ly >= layer.height as f32 * layer.step
                            {
                                continue;
                            }
                            let s = layer.sample(lx, ly);
                            for k in 0..3 {
                                c[k] = c[k] * (1.0 - s[3]) + s[k];
                            }
                        }
                        let t = ty + px % tile.size;
                        let (g, a) = (tile.gray[t], tile.alpha[t]);
                        out[0] = to_u8(apply_grain(mode, c[2], g, a));
                        out[1] = to_u8(apply_grain(mode, c[1], g, a));
                        out[2] = to_u8(apply_grain(mode, c[0], g, a));
                        out[3] = 255;
                    }
                }
            });
        }
    });
    RgbaImage::from_raw(pw as u32, ph as u32, buf).unwrap_or_else(|| RgbaImage::new(1, 1))
}

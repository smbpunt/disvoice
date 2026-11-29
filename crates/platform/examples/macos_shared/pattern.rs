//! Mire NV12 des exemples T20 (jetable) : barres qui défilent, carré qui
//! rebondit, pavé de bruit et numéro d'image en code-barres. Sert à
//! `macos_codec` (images générées) et à `macos_mire` (contenu qui bouge à
//! l'écran, pour la capture).

#![allow(dead_code)]

use clap::ValueEnum;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Noise {
    /// Pas de pavé.
    None,
    /// Carrés de 4 × 4 pixels de gris aléatoire.
    Blocks,
    /// Bruit blanc pixel par pixel (incompressible).
    White,
}

/// Bits du numéro d'image incrustés en haut à gauche.
pub const BARCODE_BITS: usize = 24;
/// Côté d'un bit, en pixels (pair).
pub const BAR: usize = 32;

pub struct Pattern {
    width: usize,
    height: usize,
    bars_y: Vec<u8>,
    bars_uv: Vec<u8>,
    noise: Noise,
    rng: u64,
}

/// Pavé de bruit, en bas à droite (loin du code-barres).
const NOISE_W: usize = 640;
const NOISE_H: usize = 360;

impl Pattern {
    pub fn new(width: usize, height: usize, noise: Noise) -> Self {
        // Huit barres de couleur (Y, U, V), lignes doublées pour que le
        // défilement soit une simple copie.
        const BARS: [(u8, u8, u8); 8] = [
            (180, 128, 128),
            (168, 44, 136),
            (145, 147, 44),
            (133, 63, 52),
            (63, 193, 204),
            (51, 109, 212),
            (28, 212, 120),
            (16, 128, 128),
        ];
        let mut bars_y = vec![0; width * 2];
        let mut bars_uv = vec![0; width * 2];
        for x in 0..width * 2 {
            let (y, u, v) = BARS[(x % width) * 8 / width];
            bars_y[x] = y;
            if x % 2 == 0 {
                bars_uv[x] = u;
                bars_uv[x + 1] = v;
            }
        }
        Self {
            width,
            height,
            bars_y,
            bars_uv,
            noise,
            rng: 0x9e37_79b9_7f4a_7c15,
        }
    }

    /// Dessine l'image `index` dans un tampon NV12 verrouillé.
    ///
    /// # Safety
    ///
    /// `y` et `uv` pointent sur des plans de `height` (resp. `height/2`)
    /// lignes de `y_stride` (resp. `uv_stride`) ≥ `width` octets.
    pub unsafe fn render(
        &mut self,
        index: u64,
        y: *mut u8,
        y_stride: usize,
        uv: *mut u8,
        uv_stride: usize,
    ) {
        let (w, h) = (self.width, self.height);
        let offset = ((index as usize) * 8) % w;
        // SAFETY: bornes garanties par l'appelant.
        unsafe {
            for row in 0..h {
                std::ptr::copy_nonoverlapping(
                    self.bars_y[offset..].as_ptr(),
                    y.add(row * y_stride),
                    w,
                );
            }
            for row in 0..h / 2 {
                std::ptr::copy_nonoverlapping(
                    self.bars_uv[offset..].as_ptr(),
                    uv.add(row * uv_stride),
                    w,
                );
            }
            // Carré blanc qui rebondit.
            let side = h / 8;
            let bounce = |t: u64, span: u64| {
                let p = t % (2 * span);
                if p < span { p } else { 2 * span - p }
            };
            let sx = (bounce(index * 7, (w - side) as u64) as usize) & !1;
            let sy = (bounce(index * 5, (h - side) as u64) as usize) & !1;
            self.fill(y, y_stride, uv, uv_stride, sx, sy, side, side, 235);
            if self.noise != Noise::None && w >= NOISE_W && h >= NOISE_H {
                let (x0, y0) = (w - NOISE_W, h - NOISE_H);
                let mut block_row = [0u8; NOISE_W];
                for row in y0..h {
                    let line = y.add(row * y_stride + x0);
                    if self.noise == Noise::Blocks && (row - y0) % 4 != 0 {
                        std::ptr::copy_nonoverlapping(block_row.as_ptr(), line, NOISE_W);
                        continue;
                    }
                    for i in 0..NOISE_W / 8 {
                        // xorshift64 : bruit pseudo-aléatoire rapide.
                        self.rng ^= self.rng << 13;
                        self.rng ^= self.rng >> 7;
                        self.rng ^= self.rng << 17;
                        let bytes = self.rng.to_le_bytes();
                        match self.noise {
                            Noise::Blocks => {
                                for j in 0..8 {
                                    block_row[i * 8 + j] = bytes[j / 4];
                                }
                            }
                            _ => block_row[i * 8..i * 8 + 8].copy_from_slice(&bytes),
                        }
                    }
                    std::ptr::copy_nonoverlapping(block_row.as_ptr(), line, NOISE_W);
                }
            }
            // Code-barres : un carré blanc (1) ou noir (0) par bit, sur
            // une bande noire.
            self.fill(
                y,
                y_stride,
                uv,
                uv_stride,
                0,
                0,
                BAR * (BARCODE_BITS + 2),
                BAR * 2,
                16,
            );
            for bit in 0..BARCODE_BITS {
                let on = (index >> bit) & 1 == 1;
                let x = BAR + bit * BAR;
                self.fill(
                    y,
                    y_stride,
                    uv,
                    uv_stride,
                    x,
                    BAR / 2,
                    BAR,
                    BAR,
                    if on { 235 } else { 16 },
                );
            }
        }
    }

    /// Rectangle de luma `luma`, chroma neutre.
    ///
    /// # Safety
    ///
    /// Mêmes conditions que `render`.
    #[allow(clippy::too_many_arguments)]
    unsafe fn fill(
        &self,
        y: *mut u8,
        y_stride: usize,
        uv: *mut u8,
        uv_stride: usize,
        x: usize,
        top: usize,
        w: usize,
        h: usize,
        luma: u8,
    ) {
        let x_end = (x + w).min(self.width);
        let y_end = (top + h).min(self.height);
        // SAFETY: rectangle borné à l'image.
        unsafe {
            for row in top..y_end {
                std::ptr::write_bytes(y.add(row * y_stride + x), luma, x_end - x);
            }
            for row in top / 2..y_end / 2 {
                std::ptr::write_bytes(uv.add(row * uv_stride + x), 128, x_end - x);
            }
        }
    }
}

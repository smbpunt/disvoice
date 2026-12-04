//! Conversion d'une image NV12 en BGRA pour un affichage par image (Windows,
//! retenu en T18 : GPUI n'y dessine pas de surface NV12). Matrice BT.709,
//! plage limitée (16 à 235, Media Foundation) ou complète (0 à 255), en
//! virgule fixe sur 16 bits ; deux lignes de luminance par ligne de
//! chrominance, deux pixels par couple (U, V). Logique pure.

use super::frame::{ColorRange, VideoFrame};

/// Coefficients d'une plage, multipliés par 2^16.
struct Matrix {
    /// Échelle de la luminance.
    luma: i32,
    /// Décalage de la luminance (16 en plage limitée).
    black: i32,
    rv: i32,
    gu: i32,
    gv: i32,
    bu: i32,
}

/// BT.709 plage complète : R = Y + 1,5748 V ; G = Y − 0,1873 U − 0,4681 V ;
/// B = Y + 1,8556 U.
const FULL: Matrix = Matrix {
    luma: 65_536,
    black: 0,
    rv: 103_206,
    gu: 12_276,
    gv: 30_679,
    bu: 121_609,
};

/// BT.709 plage limitée : luminance × 255/219, chrominance × 255/224.
const LIMITED: Matrix = Matrix {
    luma: 76_309,
    black: 16,
    rv: 117_489,
    gu: 13_975,
    gv: 34_925,
    bu: 138_438,
};

impl VideoFrame {
    /// Écrit l'image en BGRA (B, G, R, 255 par pixel, lignes sans marge)
    /// dans `out`, remplacé : `largeur × hauteur × 4` octets.
    pub fn write_bgra(&self, out: &mut Vec<u8>) {
        let matrix = match self.range() {
            ColorRange::Limited => &LIMITED,
            ColorRange::Full => &FULL,
        };
        let width = self.size().width() as usize;
        out.clear();
        out.resize(self.size().pixels() * 4, 0);
        let rows = self.luma().chunks_exact(width);
        let pixels = out.chunks_exact_mut(width * 4);
        for (row, (luma, line)) in rows.zip(pixels).enumerate() {
            let chroma = &self.chroma()[(row / 2) * width..][..width];
            convert_row(matrix, luma, chroma, line);
        }
    }
}

/// Une ligne : `luma` et `chroma` font la largeur, `out` quatre fois plus.
fn convert_row(matrix: &Matrix, luma: &[u8], chroma: &[u8], out: &mut [u8]) {
    let clamp = |value: i32| ((value + 32_768) >> 16).clamp(0, 255) as u8;
    let pairs = luma
        .as_chunks::<2>()
        .0
        .iter()
        .zip(chroma.as_chunks::<2>().0);
    for ((ys, uv), pixels) in pairs.zip(out.as_chunks_mut::<8>().0) {
        let u = i32::from(uv[0]) - 128;
        let v = i32::from(uv[1]) - 128;
        let red = matrix.rv * v;
        let green = -matrix.gu * u - matrix.gv * v;
        let blue = matrix.bu * u;
        for (index, &y) in ys.iter().enumerate() {
            let y = matrix.luma * (i32::from(y) - matrix.black);
            let pixel = &mut pixels[index * 4..index * 4 + 4];
            pixel.copy_from_slice(&[clamp(y + blue), clamp(y + green), clamp(y + red), 255]);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::media::FrameSize;

    /// Image 2 × 2 d'une seule couleur.
    fn plain(range: ColorRange, (y, u, v): (u8, u8, u8)) -> VideoFrame {
        let size = FrameSize::new(2, 2).unwrap();
        VideoFrame::new(size, range, Duration::ZERO, vec![y, y, y, y, u, v]).unwrap()
    }

    fn first_pixel(frame: &VideoFrame) -> [u8; 4] {
        let mut out = Vec::new();
        frame.write_bgra(&mut out);
        assert_eq!(out.len(), 16);
        assert!(out.chunks(4).all(|pixel| pixel == &out[..4]));
        [out[0], out[1], out[2], out[3]]
    }

    fn close(actual: [u8; 4], expected: [u8; 4]) -> bool {
        actual.iter().zip(expected).all(|(a, e)| a.abs_diff(e) <= 2)
    }

    #[test]
    fn black_white_and_grey_in_both_ranges() {
        let cases = [
            (ColorRange::Limited, (16, 128, 128), [0, 0, 0, 255]),
            (ColorRange::Limited, (235, 128, 128), [255, 255, 255, 255]),
            (ColorRange::Limited, (126, 128, 128), [128, 128, 128, 255]),
            // Au-delà de la plage limitée : borné, jamais replié.
            (ColorRange::Limited, (0, 128, 128), [0, 0, 0, 255]),
            (ColorRange::Limited, (255, 128, 128), [255, 255, 255, 255]),
            (ColorRange::Full, (0, 128, 128), [0, 0, 0, 255]),
            (ColorRange::Full, (255, 128, 128), [255, 255, 255, 255]),
            (ColorRange::Full, (128, 128, 128), [128, 128, 128, 255]),
        ];
        for (range, yuv, bgra) in cases {
            let pixel = first_pixel(&plain(range, yuv));
            assert!(close(pixel, bgra), "{range:?} {yuv:?} : {pixel:?}");
        }
    }

    #[test]
    fn primaries_follow_bt709() {
        // Rouge, vert et bleu purs, codés en BT.709 dans chaque plage.
        let cases = [
            (ColorRange::Limited, (63, 102, 240), [0, 0, 255, 255]),
            (ColorRange::Limited, (173, 42, 26), [0, 255, 0, 255]),
            (ColorRange::Limited, (32, 240, 118), [255, 0, 0, 255]),
            (ColorRange::Full, (54, 99, 255), [0, 0, 255, 255]),
            (ColorRange::Full, (182, 30, 12), [0, 255, 0, 255]),
            (ColorRange::Full, (18, 255, 116), [255, 0, 0, 255]),
        ];
        for (range, yuv, bgra) in cases {
            let pixel = first_pixel(&plain(range, yuv));
            assert!(close(pixel, bgra), "{range:?} {yuv:?} : {pixel:?}");
        }
    }

    #[test]
    fn each_chroma_pair_colours_a_two_by_two_block() {
        // 4 × 2 : bloc de gauche gris, bloc de droite rouge (plage complète).
        let size = FrameSize::new(4, 2).unwrap();
        let data = vec![128, 128, 54, 54, 128, 128, 54, 54, 128, 128, 99, 255];
        let frame = VideoFrame::new(size, ColorRange::Full, Duration::ZERO, data).unwrap();
        let mut out = vec![1; 3];
        frame.write_bgra(&mut out);
        assert_eq!(out.len(), 4 * 2 * 4);
        for row in out.chunks(16) {
            for (column, pixel) in row.chunks(4).enumerate() {
                let pixel = [pixel[0], pixel[1], pixel[2], pixel[3]];
                let expected = if column < 2 {
                    [128, 128, 128, 255]
                } else {
                    [0, 0, 255, 255]
                };
                assert!(close(pixel, expected), "colonne {column} : {pixel:?}");
            }
        }
    }
}

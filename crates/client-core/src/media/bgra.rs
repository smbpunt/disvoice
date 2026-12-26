//! Conversion of an NV12 image to BGRA for frame-by-frame display (Windows,
//! chosen in T18: GPUI draws no NV12 surface there). BT.709 matrix,
//! limited range (16 to 235, Media Foundation) or full range (0 to 255), in
//! 16-bit fixed point: narrow numbers, that the compiler processes eight or
//! more at a time. Pure logic.

use super::frame::{ColorRange, VideoFrame};

/// Fractional bits of the numbers below. The largest that a luma and its
/// colour can reach stay within an `i16`, their sum saturates.
const BITS: u32 = 6;

/// The alpha byte, 255, above that of the red.
const OPAQUE: i16 = i16::from_be_bytes([255, 0]);

/// Coefficients of a range, multiplied by 2^[`BITS`].
struct Matrix {
    /// Luma scale.
    luma: i16,
    /// Luma offset (16 in limited range).
    black: i16,
    /// Added before the fractional bits are dropped, so that the greys are the
    /// closest to the exact ones: a half where the luma scale is exact, less
    /// where it had to be rounded up.
    rounding: i16,
    rv: i16,
    gu: i16,
    gv: i16,
    bu: i16,
}

/// BT.709 full range: R = Y + 1.5748 V; G = Y − 0.1873 U − 0.4681 V;
/// B = Y + 1.8556 U.
const FULL: Matrix = Matrix {
    luma: 64,
    black: 0,
    rounding: 1 << (BITS - 1),
    rv: 101,
    gu: 12,
    gv: 30,
    bu: 119,
};

/// BT.709 limited range: luma × 255/219, chroma × 255/224.
const LIMITED: Matrix = Matrix {
    luma: 75,
    black: 16,
    rounding: 0,
    rv: 115,
    gu: 14,
    gv: 34,
    bu: 135,
};

/// The working rows of a conversion, one entry per pixel.
struct Rows {
    /// What the chroma adds to each pixel, by channel: one pair of columns
    /// per pair (U, V).
    blue: Vec<[i16; 2]>,
    green: Vec<[i16; 2]>,
    red: Vec<[i16; 2]>,
    /// The two halves of each pixel: blue and green, red and alpha.
    halves: (Vec<i16>, Vec<i16>),
}

impl Rows {
    fn new(width: usize) -> Self {
        let tint = vec![[0; 2]; width / 2];
        Self {
            blue: tint.clone(),
            green: tint.clone(),
            red: tint,
            halves: (vec![0; width], vec![0; width]),
        }
    }

    /// Reads a row of chroma, for the two rows of luma that share it.
    fn tint(&mut self, matrix: &Matrix, chroma: &[u8]) {
        let tints = self.blue.iter_mut().zip(&mut self.green).zip(&mut self.red);
        for (((blue, green), red), [u, v]) in tints.zip(chroma.as_chunks::<2>().0) {
            let (u, v) = (i16::from(*u) - 128, i16::from(*v) - 128);
            *blue = [matrix.bu * u; 2];
            *green = [-matrix.gu * u - matrix.gv * v; 2];
            *red = [matrix.rv * v; 2];
        }
    }

    /// Writes a row of pixels, four bytes for each `luma`. In two passes:
    /// written in one, the bytes of a pixel are put together the slow way on
    /// x86-64, which doubles the instructions.
    fn write(&mut self, matrix: &Matrix, luma: &[u8], out: &mut [u8]) {
        let channel = |y: i16, tint: i16| (y.saturating_add(tint) >> BITS).clamp(0, 255);
        let tints = self.blue.as_flattened().iter();
        let tints = tints.zip(self.green.as_flattened());
        let tints = tints.zip(self.red.as_flattened());
        let (low, high) = &mut self.halves;
        let halves = low.iter_mut().zip(high.iter_mut());
        for (((low, high), y), ((blue, green), red)) in halves.zip(luma).zip(tints) {
            let y = matrix.luma * (i16::from(*y) - matrix.black) + matrix.rounding;
            *low = channel(y, *blue) | channel(y, *green) << 8;
            *high = channel(y, *red) | OPAQUE;
        }
        let pixels = out.as_chunks_mut::<4>().0.iter_mut();
        for (pixel, (low, high)) in pixels.zip(low.iter().zip(high.iter())) {
            let ([blue, green], [red, alpha]) = (low.to_le_bytes(), high.to_le_bytes());
            *pixel = [blue, green, red, alpha];
        }
    }
}

impl VideoFrame {
    /// Writes the image as BGRA (B, G, R, 255 per pixel, rows without padding)
    /// into `out`, replaced: `width × height × 4` bytes.
    pub fn write_bgra(&self, out: &mut Vec<u8>) {
        let matrix = match self.range() {
            ColorRange::Limited => &LIMITED,
            ColorRange::Full => &FULL,
        };
        let width = self.size().width() as usize;
        out.clear();
        out.resize(self.size().pixels() * 4, 0);
        // One row of chroma for two of luma.
        let mut working = Rows::new(width);
        let rows = self.luma().chunks_exact(2 * width);
        let pixels = out.chunks_exact_mut(2 * width * 4);
        for ((rows, pixels), chroma) in rows.zip(pixels).zip(self.chroma().chunks_exact(width)) {
            working.tint(matrix, chroma);
            let pixels = pixels.chunks_exact_mut(width * 4);
            for (luma, line) in rows.chunks_exact(width).zip(pixels) {
                working.write(matrix, luma, line);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::media::FrameSize;

    /// Largest difference allowed with the exact colour, out of 255: the price
    /// of 16-bit numbers.
    const TOLERANCE: u8 = 3;

    /// A 2 × 2 image of a single color.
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
        actual
            .iter()
            .zip(expected)
            .all(|(a, e)| a.abs_diff(e) <= TOLERANCE)
    }

    #[test]
    fn black_white_and_grey_in_both_ranges() {
        let cases = [
            (ColorRange::Limited, (16, 128, 128), [0, 0, 0, 255]),
            (ColorRange::Limited, (235, 128, 128), [255, 255, 255, 255]),
            (ColorRange::Limited, (126, 128, 128), [128, 128, 128, 255]),
            // Beyond the limited range: clamped, never wrapped.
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
        // Pure red, green and blue, coded in BT.709 in each range.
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
        // 4 × 2: left block gray, right block red (full range).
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

    /// A pixel by the definition of BT.709, rounded.
    fn exact(range: ColorRange, [y, u, v]: [u8; 3]) -> [u8; 4] {
        let (offset, luma, chroma) = match range {
            ColorRange::Full => (0.0, 1.0, 1.0),
            ColorRange::Limited => (16.0, 255.0 / 219.0, 255.0 / 224.0),
        };
        let y = (f32::from(y) - offset) * luma;
        let (u, v) = (
            (f32::from(u) - 128.0) * chroma,
            (f32::from(v) - 128.0) * chroma,
        );
        let byte = |value: f32| (value + 0.5).clamp(0.0, 255.0) as u8;
        let green = y - 0.1873 * u - 0.4681 * v;
        [byte(y + 1.8556 * u), byte(green), byte(y + 1.5748 * v), 255]
    }

    /// The exact colour, within the tolerance, for every luma under a
    /// chroma value out of three and the extreme ones, and an exact alpha.
    #[test]
    fn colours_stay_close_to_the_exact_ones() {
        let size = FrameSize::new(256, 2).unwrap();
        let mut out = Vec::new();
        for range in [ColorRange::Limited, ColorRange::Full] {
            let mut worst = 0;
            let values = || (0..=u8::MAX).step_by(3);
            for (u, v) in values().flat_map(|u| values().map(move |v| (u, v))) {
                let mut data: Vec<u8> = (0..=u8::MAX).chain((0..=u8::MAX).rev()).collect();
                data.extend([u, v].repeat(128));
                let frame = VideoFrame::new(size, range, Duration::ZERO, data).unwrap();
                frame.write_bgra(&mut out);
                for (pixel, y) in out.as_chunks::<4>().0.iter().zip(frame.luma()) {
                    let expected = exact(range, [*y, u, v]);
                    assert_eq!(pixel[3], 255);
                    let gaps = pixel.iter().zip(expected).map(|(a, b)| a.abs_diff(b));
                    worst = gaps.max().unwrap().max(worst);
                }
            }
            assert!(worst <= TOLERANCE, "{range:?}: {worst} out of 255");
        }
    }

    /// Text and backgrounds are mostly grey: 1 out of 255 at most.
    #[test]
    fn greys_are_closer_still() {
        for range in [ColorRange::Limited, ColorRange::Full] {
            for y in 0..=u8::MAX {
                let pixel = first_pixel(&plain(range, (y, 128, 128)));
                assert_eq!([pixel[0], pixel[1]], [pixel[1], pixel[2]], "{range:?} {y}");
                assert!(
                    pixel[0].abs_diff(exact(range, [y, 128, 128])[0]) <= 1,
                    "{range:?} {y}"
                );
            }
        }
    }

    /// Every pixel of an image has the colour of its own luma and chroma,
    /// whatever its width: the vectorised loops lose no column.
    #[test]
    fn every_width_is_converted_to_its_last_column() {
        for width in (2..=70).step_by(2) {
            let size = FrameSize::new(width, 6).unwrap();
            let data = (0..size.nv12_len()).map(|at| (at * 91) as u8).collect();
            let frame = VideoFrame::new(size, ColorRange::Full, Duration::ZERO, data).unwrap();
            let mut out = Vec::new();
            frame.write_bgra(&mut out);
            assert_eq!(out.len(), size.pixels() * 4);
            let width = width as usize;
            for (at, pixel) in out.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = (at % width, at / width);
                let pair = &frame.chroma()[y / 2 * width + x / 2 * 2..][..2];
                let expected = exact(ColorRange::Full, [frame.luma()[at], pair[0], pair[1]]);
                let gaps = pixel.iter().zip(expected).map(|(a, b)| a.abs_diff(b));
                assert!(
                    gaps.max() <= Some(TOLERANCE),
                    "column {x} of {width}, row {y}"
                );
            }
        }
    }
}

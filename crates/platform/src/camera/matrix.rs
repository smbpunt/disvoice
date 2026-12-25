//! Colours of a camera that codes them the old way (BT.601: many webcams on a
//! cable, and small formats), brought to those of the whole video chain
//! (BT.709). Pure computations.

use disvoice_client_core::media::{ColorRange, MediaError, VideoFrame};

/// One, in the fixed-point numbers below.
const ONE: i32 = 1 << 16;

/// Conversion of a pixel: what the two chroma values add to the luma, then the
/// two chroma values from the two old ones.
struct Matrix {
    luma: [i32; 2],
    blue: [i32; 2],
    red: [i32; 2],
}

/// BT.601 to RGB, then to BT.709: the grey axis does not move.
const fn matrix(range: ColorRange) -> Matrix {
    // Luma counts on 219 steps and chroma on 224 in limited range.
    let luma = match range {
        ColorRange::Full => [-7_746, -13_939],
        ColorRange::Limited => [-7_573, -13_627],
    };
    Matrix {
        luma,
        blue: [66_758, 7_512],
        red: [4_918, 67_196],
    }
}

impl Matrix {
    /// What a pair of old chroma values adds to the luma of its four pixels:
    /// 43 at most, either way.
    fn shift(&self, pair: [u8; 2]) -> i16 {
        weighted(self.luma, pair) as i16
    }

    /// The new pair of chroma values.
    fn chroma(&self, pair: [u8; 2]) -> [u8; 2] {
        [self.blue, self.red].map(|by| (weighted(by, pair) + 128).clamp(0, 255) as u8)
    }
}

/// Weighted sum of the two values of a chroma pair, rounded.
fn weighted(by: [i32; 2], [u, v]: [u8; 2]) -> i32 {
    (by[0] * (i32::from(u) - 128) + by[1] * (i32::from(v) - 128) + ONE / 2) >> 16
}

/// The BT.601 image `frame`, in BT.709.
pub(super) fn to_bt709(frame: &VideoFrame) -> Result<VideoFrame, MediaError> {
    let matrix = matrix(frame.range());
    let width = frame.size().width() as usize;
    let mut data = vec![0; frame.data().len()];
    let (luma, chroma) = data.split_at_mut(frame.size().pixels());
    // One row of chroma for two of luma, one pair for two pixels. Short loops,
    // one thing each: the compiler vectorises them.
    let mut shifts = vec![[0i16; 2]; width / 2];
    let old_rows = frame.luma().chunks_exact(2 * width);
    let old_pairs = frame.chroma().chunks_exact(width);
    let rows = luma.chunks_exact_mut(2 * width);
    let pairs = chroma.chunks_exact_mut(width);
    for ((old_rows, old_pairs), (rows, pairs)) in old_rows.zip(old_pairs).zip(rows.zip(pairs)) {
        let old_pairs = old_pairs.as_chunks::<2>().0;
        for (shift, old) in shifts.iter_mut().zip(old_pairs) {
            *shift = [matrix.shift(*old); 2];
        }
        for (new, old) in pairs.as_chunks_mut::<2>().0.iter_mut().zip(old_pairs) {
            *new = matrix.chroma(*old);
        }
        let old_rows = old_rows.chunks_exact(width);
        for (row, old_row) in rows.chunks_exact_mut(width).zip(old_rows) {
            let shifted = old_row.iter().zip(shifts.as_flattened());
            for (new, (old, shift)) in row.iter_mut().zip(shifted) {
                *new = (i16::from(*old) + shift).clamp(0, 255) as u8;
            }
        }
    }
    VideoFrame::new(frame.size(), frame.range(), frame.timestamp(), data)
}

#[cfg(test)]
pub(super) mod tests {
    use std::time::Duration;

    use disvoice_client_core::media::FrameSize;

    use super::*;

    /// Weights of red and blue in the luma of each standard.
    pub(in crate::camera) const BT601: (f64, f64) = (0.299, 0.114);
    pub(in crate::camera) const BT709: (f64, f64) = (0.2126, 0.0722);

    /// Y, Cb and Cr of a colour, by the definition of the standard.
    pub(in crate::camera) fn code(
        [r, g, b]: [f64; 3],
        (red, blue): (f64, f64),
        range: ColorRange,
    ) -> [u8; 3] {
        let y = red * r + (1.0 - red - blue) * g + blue * b;
        let (u, v) = (
            (b - y) / (2.0 * (1.0 - blue)),
            (r - y) / (2.0 * (1.0 - red)),
        );
        let (offset, luma, chroma) = match range {
            ColorRange::Full => (0.0, 255.0, 255.0),
            ColorRange::Limited => (16.0, 219.0, 224.0),
        };
        let byte = |value: f64| value.round().clamp(0.0, 255.0) as u8;
        [
            byte(offset + luma * y),
            byte(128.0 + chroma * u),
            byte(128.0 + chroma * v),
        ]
    }

    fn plain([y, u, v]: [u8; 3], range: ColorRange) -> VideoFrame {
        let size = FrameSize::new(4, 2).unwrap();
        let data = vec![y, y, y, y, y, y, y, y, u, v, u, v];
        VideoFrame::new(size, range, Duration::from_millis(7), data).unwrap()
    }

    #[test]
    fn colours_are_those_of_the_standard_of_the_chain() {
        let colours = [
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.5, 0.5, 0.5],
            [0.7, 0.2, 0.2],
            [0.2, 0.7, 0.2],
            [0.2, 0.2, 0.7],
            // Skin.
            [0.88, 0.67, 0.54],
        ];
        for range in [ColorRange::Full, ColorRange::Limited] {
            for colour in colours {
                let converted = to_bt709(&plain(code(colour, BT601, range), range)).unwrap();
                let expected = plain(code(colour, BT709, range), range);
                assert_eq!(converted.timestamp(), expected.timestamp());
                let bytes = converted.data().iter().zip(expected.data());
                for (got, wanted) in bytes {
                    assert!(got.abs_diff(*wanted) <= 1, "{colour:?} {range:?}");
                }
            }
        }
    }

    /// The conversion pixel by pixel, the definition of the result.
    fn reference(frame: &VideoFrame) -> Vec<u8> {
        let matrix = matrix(frame.range());
        let (width, luma) = (frame.size().width() as usize, frame.size().pixels());
        let sum = |by: [i32; 2], u: i32, v: i32| (by[0] * u + by[1] * v + ONE / 2) >> 16;
        let mut data = frame.data().to_vec();
        for (at, pair) in frame.chroma().as_chunks::<2>().0.iter().enumerate() {
            let (u, v) = (i32::from(pair[0]) - 128, i32::from(pair[1]) - 128);
            let (x, y) = (at % (width / 2) * 2, at / (width / 2) * 2);
            for pixel in [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)] {
                let pixel = &mut data[pixel.1 * width + pixel.0];
                *pixel = (i32::from(*pixel) + sum(matrix.luma, u, v)).clamp(0, 255) as u8;
            }
            data[luma + 2 * at] = (sum(matrix.blue, u, v) + 128).clamp(0, 255) as u8;
            data[luma + 2 * at + 1] = (sum(matrix.red, u, v) + 128).clamp(0, 255) as u8;
        }
        data
    }

    /// Every pair of chroma values, over lumas of the whole range and those
    /// that it brings past either end. Then small sizes whose halves are odd,
    /// read from rows with a stride.
    #[test]
    fn the_result_is_that_of_the_conversion_pixel_by_pixel() {
        let size = FrameSize::new(512, 512).unwrap();
        for range in [ColorRange::Full, ColorRange::Limited] {
            for step in 0..16u8 {
                // The four pixels of a pair.
                let rows = [
                    [3 * step, 255 - 3 * step].repeat(256),
                    [16 * step, 16 * step + 8].repeat(256),
                ];
                let mut data = rows.concat().repeat(256);
                data.extend((0..=u16::MAX).flat_map(u16::to_be_bytes));
                let frame = VideoFrame::new(size, range, Duration::ZERO, data).unwrap();
                assert!(to_bt709(&frame).unwrap().data() == reference(&frame));
            }
            for (width, height) in [(2, 2), (6, 2), (18, 10), (34, 6), (854, 480)] {
                let size = FrameSize::new(width, height).unwrap();
                let (stride, luma) = (width as usize + 6, height as usize);
                let bytes: Vec<u8> = (0..luma * 3 / 2 * stride)
                    .map(|at| (at * 167 + at / stride * 29) as u8)
                    .collect();
                let (luma, chroma) = bytes.split_at(luma * stride);
                let (luma, chroma) = ((luma, stride), (chroma, stride));
                let frame = VideoFrame::from_planes(size, range, Duration::ZERO, luma, chroma);
                let frame = frame.unwrap();
                assert!(
                    to_bt709(&frame).unwrap().data() == reference(&frame),
                    "{size:?}"
                );
            }
        }
    }
}

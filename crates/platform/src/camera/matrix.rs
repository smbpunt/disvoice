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

/// The BT.601 image `frame`, in BT.709.
pub(super) fn to_bt709(frame: &VideoFrame) -> Result<VideoFrame, MediaError> {
    let matrix = matrix(frame.range());
    let width = frame.size().width() as usize;
    let mut data = frame.data().to_vec();
    let (luma, chroma) = data.split_at_mut(frame.size().pixels());
    let sum = |by: [i32; 2], u: i32, v: i32| (by[0] * u + by[1] * v + ONE / 2) >> 16;
    // One row of chroma for two of luma, one pair for two pixels.
    for (rows, chroma) in luma
        .chunks_exact_mut(2 * width)
        .zip(chroma.chunks_exact_mut(width))
    {
        let (top, bottom) = rows.split_at_mut(width);
        let (top, bottom) = (top.as_chunks_mut::<2>().0, bottom.as_chunks_mut::<2>().0);
        let blocks = top.iter_mut().zip(bottom);
        for ((top, bottom), pair) in blocks.zip(chroma.as_chunks_mut::<2>().0) {
            let (u, v) = (i32::from(pair[0]) - 128, i32::from(pair[1]) - 128);
            let shift = sum(matrix.luma, u, v);
            for pixel in top.iter_mut().chain(bottom) {
                *pixel = (i32::from(*pixel) + shift).clamp(0, 255) as u8;
            }
            pair[0] = (sum(matrix.blue, u, v) + 128).clamp(0, 255) as u8;
            pair[1] = (sum(matrix.red, u, v) + 128).clamp(0, 255) as u8;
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
}

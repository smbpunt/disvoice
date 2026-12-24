//! Reduction of an NV12 image by area average, on the processor (F468):
//! rows first (sums of 16 bits, vectorised by the compiler), then columns.

use disvoice_client_core::media::{FrameSize, VideoFrame};

/// Weights of one side: for each output index, the first source index and
/// the weights of the ones that follow; each set sums to 256.
struct Axis(Vec<(usize, Vec<u16>)>);

impl Axis {
    fn new(source: usize, target: usize) -> Self {
        let ratio = source as f64 / target as f64;
        let spans = (0..target)
            .map(|index| {
                let (from, to) = (index as f64 * ratio, (index + 1) as f64 * ratio);
                let first = from.floor() as usize;
                let last = (to.ceil() as usize).min(source).max(first + 1);
                let mut weights: Vec<u16> = (first..last)
                    .map(|s| {
                        let cover = (to.min((s + 1) as f64) - from.max(s as f64)).max(0.0);
                        (cover / ratio * 256.0).round() as u16
                    })
                    .collect();
                // The rounding goes to the heaviest weight.
                let sum: i32 = weights.iter().map(|w| i32::from(*w)).sum();
                if let Some(heaviest) = weights.iter_mut().max() {
                    *heaviest = (i32::from(*heaviest) + 256 - sum) as u16;
                }
                (first, weights)
            })
            .collect();
        Self(spans)
    }
}

/// Reducer from one size to another: its tables and its line are kept.
pub struct Reducer {
    from: FrameSize,
    to: FrameSize,
    luma: (Axis, Axis),
    chroma: (Axis, Axis),
    line: Vec<u16>,
}

impl Reducer {
    pub fn new(from: FrameSize, to: FrameSize) -> Self {
        let (fw, fh) = (from.width() as usize, from.height() as usize);
        let (tw, th) = (to.width() as usize, to.height() as usize);
        Self {
            from,
            to,
            luma: (Axis::new(fw, tw), Axis::new(fh, th)),
            chroma: (Axis::new(fw / 2, tw / 2), Axis::new(fh / 2, th / 2)),
            line: vec![0; fw],
        }
    }

    pub fn reduce(&mut self, frame: &VideoFrame) -> VideoFrame {
        assert_eq!(frame.size(), self.from);
        let mut out = Vec::with_capacity(self.to.nv12_len());
        let width = self.from.width() as usize;
        plane::<1>(frame.luma(), width, &self.luma, &mut self.line, &mut out);
        plane::<2>(frame.chroma(), width, &self.chroma, &mut self.line, &mut out);
        VideoFrame::new(self.to, frame.range(), frame.timestamp(), out).expect("reduced size")
    }
}

/// One plane of `C` interleaved channels.
fn plane<const C: usize>(
    source: &[u8],
    stride: usize,
    (columns, rows): &(Axis, Axis),
    line: &mut [u16],
    out: &mut Vec<u8>,
) {
    for (first, weights) in &rows.0 {
        line.fill(0);
        for (offset, weight) in weights.iter().enumerate() {
            let row = &source[(first + offset) * stride..][..stride];
            for (sum, value) in line.iter_mut().zip(row) {
                // At most 255 x 256: fits in 16 bits.
                *sum = sum.wrapping_add(u16::from(*value).wrapping_mul(*weight));
            }
        }
        for (first, weights) in &columns.0 {
            let mut sums = [32_768u32; C];
            for (pixel, weight) in line[first * C..].chunks_exact(C).zip(weights) {
                for channel in 0..C {
                    sums[channel] += u32::from(pixel[channel]) * u32::from(*weight);
                }
            }
            out.extend(sums.map(|sum| (sum >> 16) as u8));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use disvoice_client_core::media::ColorRange;

    use super::*;

    #[test]
    fn a_plain_image_keeps_its_values_and_edges_stay_in_place() {
        let from = FrameSize::QUAD_HD;
        let to = FrameSize::new(960, 540).unwrap();
        let mut data = vec![255u8; from.pixels()];
        data.extend([90u8, 200].repeat(from.pixels() / 4));
        // Left half black.
        for row in data[..from.pixels()].chunks_mut(2560) {
            row[..1280].fill(0);
        }
        let frame = VideoFrame::new(from, ColorRange::Full, Duration::ZERO, data).unwrap();
        let small = Reducer::new(from, to).reduce(&frame);
        assert_eq!(small.size(), to);
        for row in small.luma().chunks(960) {
            assert!(row[..480].iter().all(|v| *v == 0));
            assert!(row[480..].iter().all(|v| *v == 255));
        }
        assert!(small.chroma().chunks(2).all(|p| p == [90, 200]));
    }
}

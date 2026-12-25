//! Light version of a share (F468): the captured image reduced on the
//! processor, in the thread of that version (T165), by area average. Text
//! stays readable, where taking one pixel out of two would cut its strokes.

use disvoice_protocol::LIGHT_SHARE_SIZE;

use crate::media::{FrameSize, MediaError, VideoFrame};

/// The weights of an output pixel add up to this, in fixed point.
const UNIT: u16 = 256;

/// Source pixels that make an output pixel, along one side.
#[derive(Debug)]
struct Span {
    first: usize,
    weights: Vec<u16>,
}

/// Spans of a side of `source` pixels reduced to `target`.
fn spans(source: usize, target: usize) -> Vec<Span> {
    let span = |index: usize| {
        // In units of 1/target of a source pixel: whole numbers only.
        let (from, to) = (index * source, (index + 1) * source);
        let (first, last) = (from / target, to.div_ceil(target));
        // Rounded on the running total, so that the sum is exact.
        let covered = |edge: usize| {
            let edge = (edge * target).clamp(from, to) - from;
            (edge * usize::from(UNIT) / source) as u16
        };
        let weights = (first..last).map(|pixel| covered(pixel + 1) - covered(pixel));
        Span {
            first,
            weights: weights.collect(),
        }
    };
    (0..target).map(span).collect()
}

/// Reduction from one size to another: its tables are kept from one image to
/// the next.
#[derive(Debug)]
struct Tables {
    from: FrameSize,
    to: FrameSize,
    luma: (Vec<Span>, Vec<Span>),
    chroma: (Vec<Span>, Vec<Span>),
}

impl Tables {
    fn new(from: FrameSize, to: FrameSize) -> Self {
        let side = |size: FrameSize| (size.width() as usize, size.height() as usize);
        let ((width, height), (small_width, small_height)) = (side(from), side(to));
        Self {
            from,
            to,
            luma: (spans(width, small_width), spans(height, small_height)),
            chroma: (
                spans(width / 2, small_width / 2),
                spans(height / 2, small_height / 2),
            ),
        }
    }
}

/// Reduces the images of a share to its light version.
#[derive(Debug)]
pub(super) struct Reducer {
    bounds: FrameSize,
    tables: Option<Tables>,
    /// Output row being added up.
    row: Vec<u16>,
}

impl Reducer {
    /// Reducer to the size of the light version of a share.
    pub(super) fn new() -> Result<Self, MediaError> {
        let (width, height) = LIGHT_SHARE_SIZE;
        Ok(Self {
            bounds: FrameSize::new(width, height)?,
            tables: None,
            row: Vec::new(),
        })
    }

    /// The image at the size of the light version, its proportions kept; one
    /// already small enough does not change.
    pub(super) fn reduce(&mut self, frame: VideoFrame) -> Result<VideoFrame, MediaError> {
        let (from, to) = (frame.size(), frame.size().fit_within(self.bounds));
        if from == to {
            return Ok(frame);
        }
        let tables = match self.tables.take() {
            Some(tables) if tables.from == from => tables,
            _ => Tables::new(from, to),
        };
        let mut small = Vec::with_capacity(tables.to.nv12_len());
        let stride = from.width() as usize;
        self.row.resize(stride, 0);
        plane::<1>(
            (frame.luma(), stride),
            &tables.luma,
            &mut self.row,
            &mut small,
        );
        plane::<2>(
            (frame.chroma(), stride),
            &tables.chroma,
            &mut self.row,
            &mut small,
        );
        self.tables = Some(tables);
        VideoFrame::new(to, frame.range(), frame.timestamp(), small)
    }
}

/// Reduces a plane of `C` interleaved channels: the rows first, a simple loop
/// that the compiler vectorises, then the columns.
fn plane<const C: usize>(
    (source, stride): (&[u8], usize),
    (columns, rows): &(Vec<Span>, Vec<Span>),
    row: &mut [u16],
    small: &mut Vec<u8>,
) {
    for span in rows {
        row.fill(0);
        let lines = source.chunks_exact(stride).skip(span.first);
        for (line, weight) in lines.zip(&span.weights) {
            for (sum, value) in row.iter_mut().zip(line) {
                // 255 × 256 at most in all: fits in 16 bits.
                *sum += u16::from(*value) * weight;
            }
        }
        for span in columns {
            let mut sums = [0u32; C];
            let pixels = row.as_chunks::<C>().0[span.first..].iter();
            for (pixel, weight) in pixels.zip(&span.weights) {
                for (sum, value) in sums.iter_mut().zip(pixel) {
                    *sum += u32::from(*value) * u32::from(*weight);
                }
            }
            // Two weightings of 8 bits, rounded.
            small.extend(sums.map(|sum| ((sum + (1 << 15)) >> 16) as u8));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::media::ColorRange;
    use crate::media::fake::{pattern, read_pattern};

    #[test]
    fn the_weights_of_every_pixel_add_up() {
        for (source, target) in [(1920, 960), (2560, 960), (1440, 540), (1670, 834), (3, 2)] {
            let spans = spans(source, target);
            assert_eq!(spans.len(), target);
            for span in &spans {
                assert_eq!(span.weights.iter().sum::<u16>(), UNIT);
                assert!(span.first + span.weights.len() <= source);
            }
        }
    }

    /// F468: 960×540 at most, proportions kept, flat areas and edges in place,
    /// a small window as it is.
    #[test]
    fn a_reduced_image_keeps_its_content_and_its_proportions() {
        let mut reducer = Reducer::new().unwrap();
        for (size, small) in [
            (FrameSize::QUAD_HD, (960, 540)),
            (FrameSize::FULL_HD, (960, 540)),
            (FrameSize::new(1670, 1080).unwrap(), (834, 540)),
            (FrameSize::new(606, 1080).unwrap(), (302, 540)),
        ] {
            let sent = pattern(size, 5, 1_234).with_timestamp(Duration::from_secs(9));
            let reduced = reducer.reduce(sent.clone()).unwrap();
            assert_eq!((reduced.size().width(), reduced.size().height()), small);
            assert_eq!(reduced.timestamp(), sent.timestamp());
            // Upright, the squares of the pattern are too narrow to be read.
            if size.width() > size.height() {
                assert_eq!(read_pattern(&reduced), (5, 1_234), "{size:?}");
            }
        }
        let size = FrameSize::QUAD_HD;
        let mut data: Vec<u8> = [[0u8; 1280], [255; 1280]].concat().repeat(1440);
        data.extend([90u8, 200].repeat(size.pixels() / 4));
        let halves = VideoFrame::new(size, ColorRange::Full, Duration::ZERO, data).unwrap();
        let reduced = reducer.reduce(halves).unwrap();
        for row in reduced.luma().chunks(960) {
            assert!(row[..480].iter().all(|value| *value == 0));
            assert!(row[480..].iter().all(|value| *value == 255));
        }
        assert!(reduced.chroma().chunks(2).all(|pair| pair == [90, 200]));

        let window = pattern(FrameSize::new(640, 360).unwrap(), 1, 7);
        assert_eq!(reducer.reduce(window.clone()).unwrap(), window);
    }
}

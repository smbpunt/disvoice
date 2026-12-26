//! Where the frames of a piece are in its file. Pure.
//!
//! In the file, each frame is preceded by its length on 2 bytes. Only the
//! place of one frame in 50 is kept in memory, 170 KB for the longest piece:
//! a read starts at the place before the frame it wants.

use std::ops::Range;

use disvoice_protocol::MUSIC_BLOCK_FRAMES;
use disvoice_protocol::companion::MusicFrame;

/// Bytes of the length of a frame.
const LENGTH_BYTES: usize = 2;

/// Frames between two places kept.
const STEP: u64 = MUSIC_BLOCK_FRAMES as u64;

/// Places of the frames written so far.
#[derive(Debug, Default)]
pub(super) struct FrameIndex {
    /// Place of the frames 0, 50, 100...
    marks: Vec<u64>,
    frames: u64,
    bytes: u64,
}

/// Part of the file to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Span {
    /// First byte.
    pub(super) start: u64,
    /// Number of bytes: at most those of a block and of the 50 frames on
    /// each side.
    pub(super) length: usize,
    /// Frames at its start that are not wanted.
    pub(super) before: usize,
    /// Frames wanted after them.
    pub(super) count: usize,
}

impl FrameIndex {
    /// Number of frames.
    pub(super) fn frames(&self) -> u64 {
        self.frames
    }

    /// Size of the file.
    pub(super) fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Adds the next frame, written at the end of the file.
    pub(super) fn add(&mut self, frame: &MusicFrame) {
        if self.frames.is_multiple_of(STEP) {
            self.marks.push(self.bytes);
        }
        self.frames += 1;
        self.bytes += (LENGTH_BYTES + frame.as_bytes().len()) as u64;
    }

    /// Where to read these frames; those that are not there are left out.
    pub(super) fn span(&self, wanted: Range<u64>) -> Span {
        let end = wanted.end.min(self.frames);
        let start = wanted.start.min(end);
        let mark = |place: u64| {
            let place = usize::try_from(place).ok();
            let mark = place.and_then(|place| self.marks.get(place));
            mark.copied().unwrap_or(self.bytes)
        };
        let (first, last) = (mark(start / STEP), mark(end.div_ceil(STEP)));
        Span {
            start: first,
            // A few blocks: fits.
            length: last.saturating_sub(first) as usize,
            before: (start % STEP) as usize,
            count: (end - start) as usize,
        }
    }
}

/// Bytes of these frames, as they are in the file.
pub(super) fn encode(frames: &[MusicFrame]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for frame in frames {
        let frame = frame.as_bytes();
        // Fits: at most MAX_MUSIC_FRAME_BYTES.
        bytes.extend_from_slice(&(frame.len() as u16).to_be_bytes());
        bytes.extend_from_slice(frame);
    }
    bytes
}

/// Frames wanted by `span`, whose bytes are given. `None`: the file is not
/// what was written.
pub(super) fn decode(mut bytes: &[u8], span: Span) -> Option<Vec<MusicFrame>> {
    let mut frames = Vec::with_capacity(span.count);
    for place in 0..span.before + span.count {
        let (length, rest) = bytes.split_first_chunk::<LENGTH_BYTES>()?;
        let (frame, rest) = rest.split_at_checked(u16::from_be_bytes(*length).into())?;
        if place >= span.before {
            frames.push(MusicFrame::new(frame.to_vec()).ok()?);
        }
        bytes = rest;
    }
    Some(frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(number: u64) -> MusicFrame {
        let mut bytes = vec![0; 1 + (number * 7 % 90) as usize];
        bytes[0] = 31 << 3;
        MusicFrame::new(bytes).unwrap()
    }

    fn piece(count: u64) -> (FrameIndex, Vec<MusicFrame>, Vec<u8>) {
        let frames: Vec<_> = (0..count).map(frame).collect();
        let mut index = FrameIndex::default();
        frames.iter().for_each(|frame| index.add(frame));
        let file = encode(&frames);
        assert_eq!(index.bytes(), file.len() as u64);
        (index, frames, file)
    }

    fn read(index: &FrameIndex, file: &[u8], wanted: Range<u64>) -> Vec<MusicFrame> {
        let span = index.span(wanted);
        let start = span.start as usize;
        decode(&file[start..start + span.length], span).unwrap()
    }

    #[test]
    fn every_block_is_found() {
        for count in [0, 1, 49, 50, 51, 100, 237] {
            let (index, frames, file) = piece(count);
            for from in 0..count + 3 {
                for wanted in [1, 2, 49, 50] {
                    let read = read(&index, &file, from..from + wanted);
                    let end = (from + wanted).min(count) as usize;
                    let start = (from as usize).min(end);
                    assert_eq!(read, frames[start..end], "{from} {wanted} {count}");
                }
            }
        }
    }

    /// The end of the longest piece costs the same as its start.
    #[test]
    fn a_read_stays_small() {
        let (index, ..) = piece(10_000);
        for from in [0, 1, 25, 9_949, 9_950, 9_999, u64::MAX - 50] {
            let span = index.span(from..from + 50);
            assert!(span.length <= 100 * 92, "{from}: {span:?}");
        }
    }

    #[test]
    fn a_file_that_changed_is_noticed() {
        let (index, _, mut file) = piece(60);
        let span = index.span(0..50);
        assert_eq!(decode(&file[..10], span), None);
        file[0] = 0xff;
        assert_eq!(decode(&file, span), None);
        file[0] = 0;
        // The first byte of the first frame: no more 20 ms.
        file[2] = 0;
        assert_eq!(decode(&file, span), None);
    }
}

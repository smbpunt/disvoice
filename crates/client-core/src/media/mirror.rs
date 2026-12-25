//! One's own camera, as in a mirror (F480): on this screen only. What is sent
//! is never turned over; this makes a copy for the display.

use super::{MediaError, VideoFrame};

/// The same picture, its left on the right.
pub(crate) fn mirrored(frame: &VideoFrame) -> Result<VideoFrame, MediaError> {
    let size = frame.size();
    let width = size.width() as usize;
    let mut data = Vec::with_capacity(size.nv12_len());
    for row in frame.luma().chunks_exact(width) {
        data.extend(row.iter().rev());
    }
    // One pair (U, V) for two pixels: the pairs change places, not U and V.
    for row in frame.chroma().chunks_exact(width) {
        data.extend(row.as_chunks::<2>().0.iter().rev().flatten());
    }
    VideoFrame::new(size, frame.range(), frame.timestamp(), data)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::media::{ColorRange, FrameSize};

    /// F480: left and right change places, colours included, and the picture
    /// given is left as it was.
    #[test]
    fn the_left_of_a_mirrored_picture_is_on_the_right() {
        let size = FrameSize::new(4, 2).unwrap();
        let data = vec![1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 20, 21];
        let at = Duration::from_secs(3);
        let frame = VideoFrame::new(size, ColorRange::Full, at, data.clone()).unwrap();
        let seen = mirrored(&frame).unwrap();
        assert_eq!(seen.luma(), [4, 3, 2, 1, 8, 7, 6, 5]);
        assert_eq!(seen.chroma(), [20, 21, 10, 11]);
        assert_eq!((seen.range(), seen.timestamp()), (ColorRange::Full, at));
        assert_eq!(frame.data(), data);
        assert_eq!(mirrored(&seen).unwrap(), frame);
    }
}

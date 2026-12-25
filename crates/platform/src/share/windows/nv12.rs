//! Reading of NV12 frames in stride-based memory (pure
//! functions): read-back GPU texture, or buffer returned by the decoder.
//!
//! The last row of a plane may be only `width` bytes (nothing
//! guarantees padding up to the stride): the required lengths
//! account for it ([`plane_len`]).

use std::time::Duration;

use disvoice_client_core::media::{ColorRange, FrameSize, MediaError, VideoFrame};

/// Bytes needed for `rows` rows of `width` bytes spaced by
/// `pitch`: the last row stops at `width`.
pub(super) fn plane_len(pitch: usize, width: usize, rows: usize) -> Option<usize> {
    match rows {
        0 => Some(0),
        _ => pitch.checked_mul(rows - 1)?.checked_add(width),
    }
}

fn too_short() -> MediaError {
    MediaError::InvalidFrame("NV12 planes too short")
}

/// Copies the first `rows` rows of a plane into `out`.
fn copy_plane(
    out: &mut Vec<u8>,
    plane: &[u8],
    pitch: usize,
    width: usize,
    rows: usize,
) -> Result<(), MediaError> {
    if pitch < width {
        return Err(MediaError::InvalidFrame(
            "pas de ligne plus court que l'image",
        ));
    }
    let needed = plane_len(pitch, width, rows).ok_or_else(too_short)?;
    let plane = plane.get(..needed).ok_or_else(too_short)?;
    for row in 0..rows {
        out.extend_from_slice(&plane[row * pitch..row * pitch + width]);
    }
    Ok(())
}

/// NV12 frame of `size` from a luma plane and a chroma plane, each with its
/// own stride.
pub(super) fn frame_from_planes(
    size: FrameSize,
    (range, timestamp): (ColorRange, Duration),
    (luma, luma_pitch): (&[u8], usize),
    (chroma, chroma_pitch): (&[u8], usize),
) -> Result<VideoFrame, MediaError> {
    let (width, height) = (size.width() as usize, size.height() as usize);
    let mut data = Vec::with_capacity(size.nv12_len());
    copy_plane(&mut data, luma, luma_pitch, width, height)?;
    copy_plane(&mut data, chroma, chroma_pitch, width, height / 2)?;
    VideoFrame::new(size, range, timestamp, data)
}

/// NV12 frame from a contiguous buffer: luma over `plane_height` rows of
/// `pitch` bytes (height aligned by the decoder, 1088 for 1080), then
/// chroma at the same stride; cropped to `size`.
pub(super) fn frame_from_buffer(
    bytes: &[u8],
    pitch: usize,
    plane_height: usize,
    size: FrameSize,
    (range, timestamp): (ColorRange, Duration),
) -> Result<VideoFrame, MediaError> {
    let plane_height = plane_height.max(size.height() as usize);
    let chroma_start = pitch.checked_mul(plane_height).ok_or_else(too_short)?;
    let chroma = bytes.get(chroma_start..).ok_or_else(too_short)?;
    let (luma, chroma) = ((bytes, pitch), (chroma, pitch));
    frame_from_planes(size, (range, timestamp), luma, chroma)
}

/// Row stride of a contiguous decoded buffer: `MF_MT_DEFAULT_STRIDE` if
/// announced and positive, otherwise the buffer width (high part of
/// `MF_MT_FRAME_SIZE`, aligned by the decoder), never less than the
/// displayed width. Taking the displayed width would shear the image whenever
/// it is not a multiple of 16.
pub(super) fn contiguous_pitch(
    default_stride: Option<u32>,
    buffer_width: u32,
    width: u32,
) -> usize {
    let announced = default_stride
        .map(|stride| stride as i32)
        .filter(|stride| *stride > 0)
        .map_or(buffer_width, |stride| stride as u32);
    announced.max(width) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_contiguous_pitch_is_the_buffer_width_without_a_stride() {
        assert_eq!(contiguous_pitch(None, 1376, 1366), 1376);
        assert_eq!(contiguous_pitch(Some(1408), 1376, 1366), 1408);
        // Negative stride (upside-down image) or zero: ignored.
        assert_eq!(contiguous_pitch(Some((-1376i32) as u32), 1376, 1366), 1376);
        assert_eq!(contiguous_pitch(Some(0), 1376, 1366), 1376);
        assert_eq!(contiguous_pitch(None, 0, 606), 606);
    }

    const START: (ColorRange, Duration) = (ColorRange::Limited, Duration::ZERO);

    /// Buffer of `pitch` × (`plane_height` + `plane_height / 2`) bytes:
    /// luma `10 + row`, chroma `200 + row`, padding 0.
    fn buffer(width: usize, pitch: usize, plane_height: usize) -> Vec<u8> {
        let mut bytes = vec![0u8; pitch * (plane_height + plane_height / 2)];
        for row in 0..plane_height {
            bytes[row * pitch..row * pitch + width].fill(10 + row as u8);
        }
        for row in 0..plane_height / 2 {
            let start = (plane_height + row) * pitch;
            bytes[start..start + width].fill(200 + row as u8);
        }
        bytes
    }

    #[test]
    fn the_chroma_plane_starts_after_the_aligned_height() {
        let size = FrameSize::new(6, 4).unwrap();
        // Stride of 8, height aligned to 8 (like 1088 for 1080).
        let frame = frame_from_buffer(&buffer(6, 8, 8), 8, 8, size, START).unwrap();
        assert_eq!(
            frame.luma(),
            [10; 6]
                .iter()
                .chain(&[11; 6])
                .chain(&[12; 6])
                .chain(&[13; 6])
                .copied()
                .collect::<Vec<_>>()
        );
        assert_eq!(&frame.data()[24..], [[200u8; 6], [201; 6]].concat());
    }

    #[test]
    fn the_last_row_may_stop_at_the_width() {
        let size = FrameSize::new(6, 4).unwrap();
        let luma = buffer(6, 8, 4);
        let chroma_start = 8 * 4;
        // Last row of each plane cut at the width.
        let luma_plane = &luma[..plane_len(8, 6, 4).unwrap()];
        let chroma_plane = &luma[chroma_start..chroma_start + plane_len(8, 6, 2).unwrap()];
        assert_eq!(luma_plane.len(), 30);
        let frame = frame_from_planes(size, START, (luma_plane, 8), (chroma_plane, 8)).unwrap();
        assert_eq!(frame.data().len(), size.nv12_len());
        // One byte fewer: refused.
        let short = &chroma_plane[..chroma_plane.len() - 1];
        assert!(frame_from_planes(size, START, (luma_plane, 8), (short, 8)).is_err());
    }

    #[test]
    fn bad_pitches_and_short_buffers_are_errors() {
        let size = FrameSize::new(6, 4).unwrap();
        assert!(
            frame_from_buffer(&buffer(6, 8, 8), 4, 8, size, START).is_err(),
            "pitch < width"
        );
        assert!(frame_from_buffer(&[0; 10], 8, 8, size, START).is_err());
        assert!(frame_from_buffer(&[], usize::MAX, 8, size, START).is_err());
        assert_eq!(plane_len(usize::MAX, 1, 3), None);
        assert_eq!(plane_len(8, 6, 0), Some(0));
    }
}

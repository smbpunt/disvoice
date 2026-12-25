//! NV12 planes of system buffers, as pure functions: a CoreVideo
//! buffer has a stride (bytes per row) often larger than the width,
//! and nothing guarantees the margin of its last row. Copies therefore never read
//! or write beyond `(rows - 1) × stride + width`.

use std::time::Duration;

use disvoice_client_core::media::{ColorRange, FrameSize, MediaError, VideoFrame};

/// `420v`: NV12, video range (16 to 235).
pub(crate) const FORMAT_VIDEO_RANGE: u32 = u32::from_be_bytes(*b"420v");

/// `420f`: NV12, full range (0 to 255), what ScreenCaptureKit returns.
pub(crate) const FORMAT_FULL_RANGE: u32 = u32::from_be_bytes(*b"420f");

/// Range of an NV12 pixel format; `None` for another format.
pub(crate) fn range_of(format: u32) -> Option<ColorRange> {
    match format {
        FORMAT_VIDEO_RANGE => Some(ColorRange::Limited),
        FORMAT_FULL_RANGE => Some(ColorRange::Full),
        _ => None,
    }
}

/// NV12 pixel format of a range.
pub(crate) fn format_of(range: ColorRange) -> u32 {
    match range {
        ColorRange::Limited => FORMAT_VIDEO_RANGE,
        ColorRange::Full => FORMAT_FULL_RANGE,
    }
}

/// Bytes covered by `rows` rows of `width` bytes at stride `stride`, the
/// last one without margin; `None` if the stride is smaller than the width.
pub(crate) fn plane_len(width: usize, rows: usize, stride: usize) -> Option<usize> {
    if stride < width {
        return None;
    }
    match rows {
        0 => Some(0),
        rows => (rows - 1).checked_mul(stride)?.checked_add(width),
    }
}

/// Plane of a system buffer: bytes, stride, and visible rows.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Plane<'a> {
    /// At least [`plane_len`] bytes.
    pub(crate) bytes: &'a [u8],
    /// Bytes per row.
    pub(crate) stride: usize,
}

/// Copies a plane's rows to `out`, without their margin.
fn pack_plane(plane: Plane<'_>, width: usize, rows: usize, out: &mut Vec<u8>) -> Option<()> {
    let needed = plane_len(width, rows, plane.stride)?;
    let bytes = plane.bytes.get(..needed)?;
    for row in 0..rows {
        let start = row * plane.stride;
        out.extend_from_slice(bytes.get(start..start + width)?);
    }
    Some(())
}

/// NV12 frame without margin from two planes of any stride.
pub(crate) fn pack(
    size: FrameSize,
    range: ColorRange,
    timestamp: Duration,
    luma: Plane<'_>,
    chroma: Plane<'_>,
) -> Result<VideoFrame, MediaError> {
    let (width, height) = (size.width() as usize, size.height() as usize);
    let mut data = Vec::with_capacity(size.nv12_len());
    pack_plane(luma, width, height, &mut data)
        .and_then(|()| pack_plane(chroma, width, height / 2, &mut data))
        .ok_or(MediaError::InvalidFrame("NV12 planes too short"))?;
    VideoFrame::new(size, range, timestamp, data)
}

/// Copies the `rows × width`-byte rows of `source` (without margin) into
/// `target`, at stride `stride`. The margin of `target` is not written.
pub(crate) fn unpack_plane(
    source: &[u8],
    width: usize,
    rows: usize,
    target: &mut [u8],
    stride: usize,
) -> Result<(), MediaError> {
    let fits = width.checked_mul(rows) == Some(source.len())
        && plane_len(width, rows, stride).is_some_and(|len| target.len() >= len);
    if !fits {
        return Err(MediaError::InvalidFrame("plan de destination trop court"));
    }
    if width == 0 {
        return Ok(());
    }
    for (row, line) in source.chunks_exact(width).enumerate() {
        let start = row * stride;
        target[start..start + width].copy_from_slice(line);
    }
    Ok(())
}

/// Extension of a limited range (16 to 235, chroma 16 to 240) to the
/// full range, the only one that GPUI's display reads (`420f`). By plane, as
/// the two do not have the same steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FullRange {
    Luma,
    Chroma,
}

impl FullRange {
    /// Stretches these values in place. Every step fits in 16 bits, without a
    /// table: the compiler vectorises these loops.
    pub(crate) fn apply(self, values: &mut [u8]) {
        match self {
            Self::Luma => {
                for value in values {
                    let above = u16::from(value.saturating_sub(16));
                    *value = (above * 255 / 219).min(255) as u8;
                }
            }
            Self::Chroma => {
                for value in values {
                    let scaled = (i16::from(*value) - 128) * 255 / 224 + 128;
                    *value = scaled.clamp(0, 255) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limited_range_is_stretched_to_full() {
        let mut luma = [16, 235, 0, 255, 126];
        FullRange::Luma.apply(&mut luma);
        assert_eq!(luma, [0, 255, 0, 255, 128]);
        let mut chroma = [16, 128, 240];
        FullRange::Chroma.apply(&mut chroma);
        assert_eq!(chroma, [1, 128, 255]);
    }

    /// The definition of the extension, value by value, in wide numbers.
    fn reference(value: u8, plane: FullRange) -> u8 {
        let (offset, span, center) = match plane {
            FullRange::Luma => (16, 219, 0),
            FullRange::Chroma => (128, 224, 128),
        };
        let scaled = (i32::from(value) - offset) * 255 / span + center;
        scaled.clamp(0, 255) as u8
    }

    /// Every value of both planes, at every length around that of the vectors.
    #[test]
    fn the_extension_is_exact_for_every_value_and_length() {
        for plane in [FullRange::Luma, FullRange::Chroma] {
            for len in (0..=70).chain([256, 511, 1670]) {
                for first in 0..=u8::MAX {
                    let source: Vec<u8> = (0..len).map(|at| first.wrapping_add(at as u8)).collect();
                    let mut stretched = source.clone();
                    plane.apply(&mut stretched);
                    let expected = source.iter().map(|value| reference(*value, plane));
                    assert!(
                        stretched.into_iter().eq(expected),
                        "{plane:?}, {len} from {first}"
                    );
                }
            }
        }
    }

    #[test]
    fn pixel_formats_map_to_ranges() {
        assert_eq!(range_of(0x3432_3076), Some(ColorRange::Limited));
        assert_eq!(range_of(0x3432_3066), Some(ColorRange::Full));
        assert_eq!(range_of(u32::from_be_bytes(*b"BGRA")), None);
        for range in [ColorRange::Limited, ColorRange::Full] {
            assert_eq!(range_of(format_of(range)), Some(range));
        }
    }

    #[test]
    fn the_last_row_needs_no_padding() {
        assert_eq!(plane_len(4, 2, 6), Some(10));
        assert_eq!(plane_len(4, 0, 6), Some(0));
        assert_eq!(plane_len(4, 2, 3), None);
        assert_eq!(plane_len(usize::MAX, 3, usize::MAX), None);
    }

    #[test]
    fn strided_planes_are_packed_even_without_trailing_padding() {
        let size = FrameSize::new(4, 2).unwrap();
        // Stride of 6 bytes; the last row stops at the width.
        let luma = [1, 2, 3, 4, 0, 0, 5, 6, 7, 8];
        let chroma = [9, 10, 11, 12];
        let frame = pack(
            size,
            ColorRange::Full,
            Duration::from_millis(5),
            Plane {
                bytes: &luma,
                stride: 6,
            },
            Plane {
                bytes: &chroma,
                stride: 8,
            },
        )
        .unwrap();
        assert_eq!(frame.luma(), &[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(frame.chroma(), &[9, 10, 11, 12]);
        assert_eq!(frame.timestamp(), Duration::from_millis(5));
        let short = Plane {
            bytes: &luma[..9],
            stride: 6,
        };
        let chroma = Plane {
            bytes: &chroma,
            stride: 4,
        };
        assert!(pack(size, ColorRange::Full, Duration::ZERO, short, chroma).is_err());
    }

    #[test]
    fn packed_rows_are_written_at_the_target_stride() {
        let mut target = [0xffu8; 10];
        unpack_plane(&[1, 2, 3, 4, 5, 6, 7, 8], 4, 2, &mut target, 6).unwrap();
        assert_eq!(target, [1, 2, 3, 4, 0xff, 0xff, 5, 6, 7, 8]);
        assert!(unpack_plane(&[1, 2, 3, 4, 5, 6, 7, 8], 4, 2, &mut target[..9], 6).is_err());
        assert!(unpack_plane(&[1, 2, 3], 4, 2, &mut target, 6).is_err());
        assert!(unpack_plane(&[1, 2, 3, 4, 5, 6, 7, 8], 4, 2, &mut target, 3).is_err());
    }
}

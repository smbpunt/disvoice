//! Image buffer for displaying a watched video (T18, T31, F461): GPUI
//! draws a full-range NV12 `CVPixelBuffer` (`420f`) backed by an
//! IOSurface directly through Metal, without conversion to BGRA. The type
//! underneath is `core-video`'s, the one `gpui::surface` expects. Filled by the
//! decoding thread of the video, and used again for later pictures.

use core_foundation::base::{CFType, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::CFDictionary;
use core_foundation::string::CFString;
use core_video::pixel_buffer::{
    CVPixelBuffer, CVPixelBufferKeys, kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
};
use core_video::r#return::kCVReturnSuccess;
use disvoice_client_core::media::{DisplayBuffer, FrameSize, MediaError, VideoFrame};

use super::nv12;

/// Buffer that `gpui::surface` draws without conversion: full range, backed by
/// an IOSurface and Metal-compatible.
pub(crate) struct SurfaceBuffer {
    buffer: CVPixelBuffer,
    size: FrameSize,
}

// SAFETY: a `CVPixelBuffer` is a Core Foundation object, whose retain and
// release are atomic, and it belongs to no thread. Its bytes are written only
// by `fill`, which takes `&mut self`, between a lock and an unlock.
unsafe impl Send for SurfaceBuffer {}
// SAFETY: same reasons; `&self` only gives the size and another reference to
// the buffer.
unsafe impl Sync for SurfaceBuffer {}

impl SurfaceBuffer {
    /// New buffer for pictures of this size.
    pub(crate) fn new(size: FrameSize) -> Result<Self, MediaError> {
        let options = CFDictionary::from_CFType_pairs(&[
            (
                CFString::from(CVPixelBufferKeys::IOSurfaceProperties),
                CFDictionary::<CFString, CFType>::from_CFType_pairs(&[]).as_CFType(),
            ),
            (
                CFString::from(CVPixelBufferKeys::MetalCompatibility),
                CFBoolean::true_value().as_CFType(),
            ),
        ]);
        let buffer = CVPixelBuffer::new(
            kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
            size.width() as usize,
            size.height() as usize,
            Some(&options),
        )
        .map_err(|status| MediaError::Codec(format!("CVPixelBufferCreate: status {status}")))?;
        if buffer.get_plane_count() != 2 {
            return Err(MediaError::InvalidFrame("buffer is not NV12"));
        }
        Ok(Self { buffer, size })
    }

    /// What `gpui::surface` draws.
    pub(crate) fn pixels(&self) -> CVPixelBuffer {
        self.buffer.clone()
    }
}

impl DisplayBuffer for SurfaceBuffer {
    fn size(&self) -> FrameSize {
        self.size
    }

    /// A limited-range frame is stretched to full range.
    fn fill(&mut self, frame: &VideoFrame) -> Result<(), MediaError> {
        if frame.size() != self.size {
            return Err(MediaError::InvalidFrame("picture of another size"));
        }
        let (width, height) = (self.size.width() as usize, self.size.height() as usize);
        if self.buffer.lock_base_address(0) != kCVReturnSuccess {
            return Err(MediaError::Codec("CVPixelBufferLockBaseAddress".into()));
        }
        let copied = copy_planes(frame, &self.buffer, width, height);
        self.buffer.unlock_base_address(0);
        copied
    }
}

/// Copies the two planes into a buffer locked for writing.
fn copy_planes(
    frame: &VideoFrame,
    buffer: &CVPixelBuffer,
    width: usize,
    height: usize,
) -> Result<(), MediaError> {
    let planes = [
        (0, frame.luma(), height, false),
        (1, frame.chroma(), height / 2, true),
    ];
    for (index, source, rows, chroma) in planes {
        // SAFETY: the buffer is locked by the caller until after this
        // function; the address is null if the plane does not exist.
        let base = unsafe { buffer.get_base_address_of_plane(index) }.cast::<u8>();
        let stride = buffer.get_bytes_per_row_of_plane(index);
        let available = buffer.get_height_of_plane(index);
        let len = nv12::plane_len(width, rows, stride)
            .filter(|_| !base.is_null() && available >= rows)
            .ok_or(MediaError::InvalidFrame("buffer plane too small"))?;
        // SAFETY: buffer locked, non-null address, `available >= rows`
        // rows of `stride` bytes, hence `len` writable bytes at `base`
        // ; nobody else writes to it (`fill` takes `&mut self`), and Metal
        // only reads it.
        let target = unsafe { std::slice::from_raw_parts_mut(base, len) };
        nv12::unpack_plane(source, width, rows, target, stride)?;
        if let Some(table) = nv12::FullRange::for_plane(frame.range(), chroma) {
            for row in target.chunks_mut(stride) {
                table.apply(&mut row[..width]);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use disvoice_client_core::media::ColorRange;

    use super::*;

    fn size() -> FrameSize {
        FrameSize::new(64, 2).unwrap()
    }

    /// Uniform frame, of this luma.
    fn frame(size: FrameSize, range: ColorRange, luma: u8) -> VideoFrame {
        let mut data = vec![luma; size.pixels()];
        data.extend(vec![128u8; size.pixels() / 2]);
        VideoFrame::new(size, range, Duration::ZERO, data).unwrap()
    }

    fn first_luma(buffer: &SurfaceBuffer) -> u8 {
        let pixels = buffer.pixels();
        assert_eq!(pixels.lock_base_address(1), kCVReturnSuccess);
        // SAFETY: buffer locked for reading, plane 0 of at least 64 bytes.
        let first = unsafe { *pixels.get_base_address_of_plane(0).cast::<u8>() };
        pixels.unlock_base_address(1);
        first
    }

    /// The buffer has the frame's size, the `420f` format, and its planes
    /// carry the values stretched to full range.
    #[test]
    fn a_limited_range_frame_becomes_a_full_range_buffer() {
        let mut buffer = SurfaceBuffer::new(size()).unwrap();
        buffer
            .fill(&frame(size(), ColorRange::Limited, 235))
            .unwrap();
        let pixels = buffer.pixels();
        assert_eq!(pixels.get_width(), 64);
        assert_eq!(pixels.get_height(), 2);
        assert_eq!(
            pixels.get_pixel_format(),
            kCVPixelFormatType_420YpCbCr8BiPlanarFullRange
        );
        assert_eq!(first_luma(&buffer), 255);
    }

    /// Filled again, it is the same buffer of the system, with the new
    /// picture; a picture of another size is refused.
    #[test]
    fn a_buffer_is_used_again_for_the_next_picture() {
        let mut buffer = SurfaceBuffer::new(size()).unwrap();
        buffer.fill(&frame(size(), ColorRange::Full, 10)).unwrap();
        let shown = buffer.pixels();
        buffer.fill(&frame(size(), ColorRange::Full, 200)).unwrap();
        assert_eq!(first_luma(&buffer), 200);
        assert_eq!(
            shown.as_concrete_TypeRef(),
            buffer.pixels().as_concrete_TypeRef()
        );

        let larger = FrameSize::new(64, 4).unwrap();
        assert!(buffer.fill(&frame(larger, ColorRange::Full, 1)).is_err());
        assert_eq!(first_luma(&buffer), 200);
    }
}

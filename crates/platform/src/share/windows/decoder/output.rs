//! NV12 output of the decoder: choice of the offered type, and reading of a
//! decoded buffer (row stride, aligned height) into a [`VideoFrame`]. The
//! images of the cameras are read the same way.

use std::time::Duration;

use disvoice_client_core::media::{ColorRange, FrameSize, MediaError, VideoFrame};
use windows::Win32::Media::MediaFoundation::{
    IMF2DBuffer2, IMFMediaType, IMFSample, IMFTransform, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE,
    MF_MT_SUBTYPE, MF2DBuffer_LockFlags_Read, MFVideoFormat_NV12,
};
use windows::core::Interface as _;

use super::super::com::failed;
use super::super::nv12::{contiguous_pitch, frame_from_buffer};
use super::super::ticks::unpack;

/// Layout of the buffers returned by the decoder. A 2D-access buffer
/// (`IMF2DBuffer2`, the case of Microsoft's decoders) gives its real stride
/// at lock time; `stride` only serves contiguous buffers.
pub(crate) struct OutputLayout {
    /// Rows of the luma plane in the buffer (aligned to 16).
    plane_height: usize,
    /// Row stride of a contiguous buffer.
    stride: usize,
}

impl OutputLayout {
    /// Picks NV12 among the offered outputs; `size` is the displayed
    /// size (the SPS's).
    pub(super) fn negotiate(transform: &IMFTransform, size: FrameSize) -> Result<Self, MediaError> {
        for index in 0.. {
            // SAFETY: walk through the types offered by a live MFT, in
            // its thread; the chosen type is handed back to it as is.
            let proposed = unsafe { transform.GetOutputAvailableType(0, index) }
                .map_err(failed("pas de sortie NV12 proposée par le décodeur"))?;
            // SAFETY: reads of attributes of a live type.
            let subtype = unsafe { proposed.GetGUID(&MF_MT_SUBTYPE) }.ok();
            if subtype != Some(MFVideoFormat_NV12) {
                continue;
            }
            // SAFETY: same, and setting of the offered type.
            unsafe { transform.SetOutputType(0, &proposed, 0) }
                .map_err(failed("SetOutputType (NV12)"))?;
            return Ok(Self::of(&proposed, size));
        }
        Err(MediaError::Codec("pas de sortie NV12".into()))
    }

    /// Layout of the buffers of type `media_type`, NV12, where `size` is
    /// displayed.
    pub(crate) fn of(media_type: &IMFMediaType, size: FrameSize) -> Self {
        // SAFETY: reads of attributes of a live type.
        let (packed, default_stride) = unsafe {
            (
                media_type.GetUINT64(&MF_MT_FRAME_SIZE).ok(),
                media_type.GetUINT32(&MF_MT_DEFAULT_STRIDE).ok(),
            )
        };
        let (buffer_width, plane_height) = packed.map_or((size.width(), size.height()), unpack);
        Self {
            plane_height: (plane_height as usize).max(size.height() as usize),
            stride: contiguous_pitch(default_stride, buffer_width, size.width()),
        }
    }

    /// Copies a decoded buffer, cropped to `size`; its range and its instant
    /// are those of `as_given`.
    pub(crate) fn read(
        &self,
        sample: &IMFSample,
        size: FrameSize,
        as_given: (ColorRange, Duration),
    ) -> Result<VideoFrame, MediaError> {
        // SAFETY: buffer of a live sample returned by the MFT.
        let buffer = unsafe { sample.GetBufferByIndex(0) }.map_err(failed("GetBufferByIndex"))?;
        if let Ok(buffer_2d) = buffer.cast::<IMF2DBuffer2>() {
            return self.read_2d(&buffer_2d, size, as_given);
        }
        let mut data = std::ptr::null_mut();
        let mut length = 0u32;
        // SAFETY: read lock on a contiguous buffer; the current length
        // is returned by the lock; unlocked afterwards.
        unsafe { buffer.Lock(&mut data, None, Some(&mut length)) }
            .map_err(failed("IMFMediaBuffer::Lock"))?;
        let pitch = self.stride;
        let frame = if data.is_null() {
            Err(MediaError::Codec("tampon décodé vide".into()))
        } else {
            // SAFETY: `length` bytes readable in the locked memory.
            let bytes = unsafe { std::slice::from_raw_parts(data.cast_const(), length as usize) };
            self.copy(bytes, pitch, size, as_given)
        };
        // SAFETY: balances the successful lock.
        let _ = unsafe { buffer.Unlock() };
        frame
    }

    /// Reads a 2D-access buffer (row stride returned by the lock).
    fn read_2d(
        &self,
        buffer: &IMF2DBuffer2,
        size: FrameSize,
        as_given: (ColorRange, Duration),
    ) -> Result<VideoFrame, MediaError> {
        let (mut scanline, mut start) = (std::ptr::null_mut(), std::ptr::null_mut());
        let (mut pitch, mut length) = (0i32, 0u32);
        // SAFETY: read lock, which also returns the start and size
        // of the buffer; unlocked before handing control back.
        unsafe {
            buffer.Lock2DSize(
                MF2DBuffer_LockFlags_Read,
                &mut scanline,
                &mut pitch,
                &mut start,
                &mut length,
            )
        }
        .map_err(failed("Lock2DSize"))?;
        let offset = (scanline as usize).checked_sub(start as usize);
        let available = offset.and_then(|offset| (length as usize).checked_sub(offset));
        let frame = match (usize::try_from(pitch), available) {
            (Ok(pitch), Some(available)) if !scanline.is_null() => {
                // SAFETY: `available` bytes readable from `scanline`,
                // in the locked memory.
                let bytes = unsafe { std::slice::from_raw_parts(scanline.cast_const(), available) };
                self.copy(bytes, pitch, size, as_given)
            }
            _ => Err(MediaError::Codec("tampon décodé à l'envers ou vide".into())),
        };
        // SAFETY: balances the successful lock; the slice is no longer used.
        let _ = unsafe { buffer.Unlock2D() };
        frame
    }

    /// NV12 planes of a buffer of stride `pitch` (bounds checked by
    /// [`frame_from_buffer`]).
    fn copy(
        &self,
        bytes: &[u8],
        pitch: usize,
        size: FrameSize,
        as_given: (ColorRange, Duration),
    ) -> Result<VideoFrame, MediaError> {
        frame_from_buffer(bytes, pitch, self.plane_height, size, as_given)
    }
}

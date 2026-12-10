//! Copy between an NV12 `CVPixelBuffer` (capture, decoder, encoder) and an in-memory
//! [`VideoFrame`]. The plane computations are in [`super::nv12`];
//! only buffer locking and reading its planes remain here.

use std::time::Duration;

use disvoice_client_core::media::{FrameSize, MediaError, VideoFrame};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetBaseAddressOfPlane, CVPixelBufferGetBytesPerRowOfPlane,
    CVPixelBufferGetHeight, CVPixelBufferGetHeightOfPlane, CVPixelBufferGetPixelFormatType,
    CVPixelBufferGetPlaneCount, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress,
    CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
};

use super::nv12::{self, Plane};

/// Locked buffer; unlocked when the guard is dropped.
struct Locked<'a> {
    buffer: &'a CVPixelBuffer,
    flags: CVPixelBufferLockFlags,
}

impl<'a> Locked<'a> {
    fn new(buffer: &'a CVPixelBuffer, flags: CVPixelBufferLockFlags) -> Result<Self, MediaError> {
        // SAFETY: `buffer` is a live buffer (borrowed for `'a`); it is
        // unlocked with the same options in `Drop`.
        let status = unsafe { CVPixelBufferLockBaseAddress(buffer, flags) };
        if status != 0 {
            return Err(MediaError::Codec(format!(
                "CVPixelBufferLockBaseAddress : statut {status}"
            )));
        }
        Ok(Self { buffer, flags })
    }

    /// Address, stride and row count of a plane; `None` if it does not exist.
    fn plane(&self, index: usize) -> Option<(*mut u8, usize, usize)> {
        let base = CVPixelBufferGetBaseAddressOfPlane(self.buffer, index).cast::<u8>();
        let stride = CVPixelBufferGetBytesPerRowOfPlane(self.buffer, index);
        let rows = CVPixelBufferGetHeightOfPlane(self.buffer, index);
        (!base.is_null()).then_some((base, stride, rows))
    }
}

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        // SAFETY: locked in `new` with these options, not yet
        // unlocked.
        unsafe {
            CVPixelBufferUnlockBaseAddress(self.buffer, self.flags);
        }
    }
}

/// Size of an NV12 buffer; error for another format or odd
/// dimensions.
fn nv12_size(buffer: &CVPixelBuffer) -> Result<FrameSize, MediaError> {
    if CVPixelBufferGetPlaneCount(buffer) != 2 {
        return Err(MediaError::InvalidFrame("tampon non NV12"));
    }
    let width = u32::try_from(CVPixelBufferGetWidth(buffer));
    let height = u32::try_from(CVPixelBufferGetHeight(buffer));
    match (width, height) {
        (Ok(width), Ok(height)) => FrameSize::new(width, height),
        _ => Err(MediaError::InvalidFrame("dimensions du tampon")),
    }
}

/// Copies an NV12 buffer (`420v` or `420f`) into an in-memory frame.
pub(crate) fn read_frame(
    buffer: &CVPixelBuffer,
    timestamp: Duration,
) -> Result<VideoFrame, MediaError> {
    let range = nv12::range_of(CVPixelBufferGetPixelFormatType(buffer))
        .ok_or(MediaError::InvalidFrame("format de pixels non NV12"))?;
    let size = nv12_size(buffer)?;
    let (width, height) = (size.width() as usize, size.height() as usize);
    let locked = Locked::new(buffer, CVPixelBufferLockFlags::ReadOnly)?;
    let mut planes = [(0usize, height), (1, height / 2)].map(|(index, rows)| {
        let (base, stride, available) = locked.plane(index)?;
        let len = nv12::plane_len(width, rows, stride).filter(|_| available >= rows)?;
        // SAFETY: the buffer is locked until the end of the function; the
        // plane has `available >= rows` rows of `stride` bytes, hence
        // `len = (rows - 1) × stride + width` readable bytes at `base`.
        let bytes = unsafe { std::slice::from_raw_parts(base, len) };
        Some(Plane { bytes, stride })
    });
    let (Some(luma), Some(chroma)) = (planes[0].take(), planes[1].take()) else {
        return Err(MediaError::InvalidFrame("plans du tampon illisibles"));
    };
    nv12::pack(size, range, timestamp, luma, chroma)
}

/// Copies an in-memory frame into an NV12 buffer of the same size.
pub(crate) fn write_frame(frame: &VideoFrame, buffer: &CVPixelBuffer) -> Result<(), MediaError> {
    if nv12_size(buffer)? != frame.size() {
        return Err(MediaError::InvalidFrame("tampon d'une autre taille"));
    }
    let (width, height) = (
        frame.size().width() as usize,
        frame.size().height() as usize,
    );
    let locked = Locked::new(buffer, CVPixelBufferLockFlags::empty())?;
    for (index, source, rows) in [(0, frame.luma(), height), (1, frame.chroma(), height / 2)] {
        let (base, stride, available) = locked
            .plane(index)
            .ok_or(MediaError::InvalidFrame("plan du tampon absent"))?;
        let len = nv12::plane_len(width, rows, stride)
            .filter(|_| available >= rows)
            .ok_or(MediaError::InvalidFrame("plan du tampon trop petit"))?;
        // SAFETY: buffer locked for writing until the end of the
        // function; `len` writable bytes at `base` (see `read_frame`),
        // and no other reference to this memory exists during the copy.
        let target = unsafe { std::slice::from_raw_parts_mut(base, len) };
        nv12::unpack_plane(source, width, rows, target, stride)?;
    }
    Ok(())
}

//! Copie entre un `CVPixelBuffer` NV12 (capture, décodeur, encodeur) et une
//! [`VideoFrame`] en mémoire. Les calculs de plans sont dans [`super::nv12`] ;
//! ici ne restent que le verrouillage du tampon et la lecture de ses plans.

use std::time::Duration;

use disvoice_client_core::media::{FrameSize, MediaError, VideoFrame};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetBaseAddressOfPlane, CVPixelBufferGetBytesPerRowOfPlane,
    CVPixelBufferGetHeight, CVPixelBufferGetHeightOfPlane, CVPixelBufferGetPixelFormatType,
    CVPixelBufferGetPlaneCount, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress,
    CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
};

use super::nv12::{self, Plane};

/// Tampon verrouillé ; déverrouillé quand le garde est lâché.
struct Locked<'a> {
    buffer: &'a CVPixelBuffer,
    flags: CVPixelBufferLockFlags,
}

impl<'a> Locked<'a> {
    fn new(buffer: &'a CVPixelBuffer, flags: CVPixelBufferLockFlags) -> Result<Self, MediaError> {
        // SAFETY: `buffer` est un tampon vivant (emprunté pour `'a`) ; il est
        // déverrouillé avec les mêmes options dans `Drop`.
        let status = unsafe { CVPixelBufferLockBaseAddress(buffer, flags) };
        if status != 0 {
            return Err(MediaError::Codec(format!(
                "CVPixelBufferLockBaseAddress : statut {status}"
            )));
        }
        Ok(Self { buffer, flags })
    }

    /// Adresse, pas et nombre de lignes d'un plan ; `None` s'il n'existe pas.
    fn plane(&self, index: usize) -> Option<(*mut u8, usize, usize)> {
        let base = CVPixelBufferGetBaseAddressOfPlane(self.buffer, index).cast::<u8>();
        let stride = CVPixelBufferGetBytesPerRowOfPlane(self.buffer, index);
        let rows = CVPixelBufferGetHeightOfPlane(self.buffer, index);
        (!base.is_null()).then_some((base, stride, rows))
    }
}

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        // SAFETY: verrouillé dans `new` avec ces options, pas encore
        // déverrouillé.
        unsafe {
            CVPixelBufferUnlockBaseAddress(self.buffer, self.flags);
        }
    }
}

/// Taille d'un tampon NV12 ; erreur pour un autre format ou des dimensions
/// impaires.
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

/// Copie un tampon NV12 (`420v` ou `420f`) dans une image en mémoire.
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
        // SAFETY: le tampon est verrouillé jusqu'à la fin de la fonction ; le
        // plan compte `available >= rows` lignes de `stride` octets, donc
        // `len = (rows - 1) × stride + width` octets lisibles à `base`.
        let bytes = unsafe { std::slice::from_raw_parts(base, len) };
        Some(Plane { bytes, stride })
    });
    let (Some(luma), Some(chroma)) = (planes[0].take(), planes[1].take()) else {
        return Err(MediaError::InvalidFrame("plans du tampon illisibles"));
    };
    nv12::pack(size, range, timestamp, luma, chroma)
}

/// Copie une image en mémoire dans un tampon NV12 de même taille.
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
        // SAFETY: tampon verrouillé en écriture jusqu'à la fin de la
        // fonction ; `len` octets inscriptibles à `base` (voir `read_frame`),
        // et aucune autre référence à cette mémoire n'existe pendant la copie.
        let target = unsafe { std::slice::from_raw_parts_mut(base, len) };
        nv12::unpack_plane(source, width, rows, target, stride)?;
    }
    Ok(())
}

//! Tampon d'image pour l'affichage d'un partage regardé (T18, T31) : GPUI
//! dessine un `CVPixelBuffer` NV12 pleine plage (`420f`) adossé à une
//! IOSurface directement par Metal, sans conversion en BGRA. Le type rendu
//! est celui de `core-video`, celui qu'attend `gpui::surface`.

use core_foundation::base::{CFType, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::CFDictionary;
use core_foundation::string::CFString;
use core_video::pixel_buffer::{
    CVPixelBuffer, CVPixelBufferKeys, kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
};
use core_video::r#return::kCVReturnSuccess;
use disvoice_client_core::media::{MediaError, VideoFrame};

use super::nv12;

/// Copie une image décodée dans un tampon neuf, prêt pour
/// `gpui::surface` : pleine plage (une image en plage limitée est étendue),
/// adossé à une IOSurface et compatible Metal.
pub(crate) fn pixel_buffer(frame: &VideoFrame) -> Result<CVPixelBuffer, MediaError> {
    let (width, height) = (
        frame.size().width() as usize,
        frame.size().height() as usize,
    );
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
        width,
        height,
        Some(&options),
    )
    .map_err(|status| MediaError::Codec(format!("CVPixelBufferCreate : statut {status}")))?;
    if buffer.get_plane_count() != 2 {
        return Err(MediaError::InvalidFrame("tampon non NV12"));
    }
    if buffer.lock_base_address(0) != kCVReturnSuccess {
        return Err(MediaError::Codec("CVPixelBufferLockBaseAddress".into()));
    }
    let copied = copy_planes(frame, &buffer, width, height);
    buffer.unlock_base_address(0);
    copied.map(|()| buffer)
}

/// Copie les deux plans dans un tampon verrouillé en écriture.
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
        // SAFETY: le tampon est verrouillé par l'appelant jusqu'après cette
        // fonction ; l'adresse est nulle si le plan n'existe pas.
        let base = unsafe { buffer.get_base_address_of_plane(index) }.cast::<u8>();
        let stride = buffer.get_bytes_per_row_of_plane(index);
        let available = buffer.get_height_of_plane(index);
        let len = nv12::plane_len(width, rows, stride)
            .filter(|_| !base.is_null() && available >= rows)
            .ok_or(MediaError::InvalidFrame("plan du tampon trop petit"))?;
        // SAFETY: tampon verrouillé, adresse non nulle, `available >= rows`
        // lignes de `stride` octets, donc `len` octets inscriptibles à `base`
        // ; le tampon vient d'être créé, personne d'autre n'y touche.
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

    use disvoice_client_core::media::{ColorRange, FrameSize};

    use super::*;

    /// Le tampon a la taille de l'image, le format `420f`, et ses plans
    /// portent les valeurs étendues à la pleine plage.
    #[test]
    fn a_limited_range_frame_becomes_a_full_range_buffer() {
        let size = FrameSize::new(64, 2).unwrap();
        let mut data = vec![235u8; 64 * 2];
        data.extend(vec![128u8; 64]);
        let frame = VideoFrame::new(size, ColorRange::Limited, Duration::ZERO, data).unwrap();
        let buffer = pixel_buffer(&frame).unwrap();
        assert_eq!(buffer.get_width(), 64);
        assert_eq!(buffer.get_height(), 2);
        assert_eq!(
            buffer.get_pixel_format(),
            kCVPixelFormatType_420YpCbCr8BiPlanarFullRange
        );
        assert_eq!(buffer.lock_base_address(1), kCVReturnSuccess);
        // SAFETY: tampon verrouillé en lecture, plan 0 d'au moins 64 octets.
        let first = unsafe { *buffer.get_base_address_of_plane(0).cast::<u8>() };
        buffer.unlock_base_address(1);
        assert_eq!(first, 255);
    }
}

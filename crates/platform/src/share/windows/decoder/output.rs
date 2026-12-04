//! Sortie NV12 du décodeur : choix du type proposé, et lecture d'un
//! tampon décodé (pas des lignes, hauteur alignée) en [`VideoFrame`].

use std::time::Duration;

use disvoice_client_core::media::{ColorRange, FrameSize, MediaError, VideoFrame};
use windows::Win32::Media::MediaFoundation::{
    IMF2DBuffer2, IMFSample, IMFTransform, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE, MF_MT_SUBTYPE,
    MF2DBuffer_LockFlags_Read, MFVideoFormat_NV12,
};
use windows::core::Interface as _;

use super::super::com::failed;

/// Disposition des tampons rendus par le décodeur.
pub(super) struct OutputLayout {
    /// Lignes du plan de luminance dans le tampon (alignées sur 16).
    plane_height: usize,
    /// Pas des lignes annoncé par le type, pour un tampon sans accès 2D.
    stride: Option<usize>,
}

impl OutputLayout {
    /// Choisit NV12 parmi les sorties proposées ; `size` est la taille
    /// affichée (celle du SPS).
    pub(super) fn negotiate(transform: &IMFTransform, size: FrameSize) -> Result<Self, MediaError> {
        for index in 0.. {
            // SAFETY: parcours des types proposés par un MFT vivant, dans
            // son fil ; le type retenu lui est rendu tel quel.
            let proposed = unsafe { transform.GetOutputAvailableType(0, index) }
                .map_err(failed("pas de sortie NV12 proposée par le décodeur"))?;
            // SAFETY: lectures d'attributs d'un type vivant.
            let subtype = unsafe { proposed.GetGUID(&MF_MT_SUBTYPE) }.ok();
            if subtype != Some(MFVideoFormat_NV12) {
                continue;
            }
            // SAFETY: idem, et réglage du type proposé.
            unsafe {
                transform
                    .SetOutputType(0, &proposed, 0)
                    .map_err(failed("SetOutputType (NV12)"))?;
                let plane_height = proposed
                    .GetUINT64(&MF_MT_FRAME_SIZE)
                    .map_or(size.height(), |packed| packed as u32);
                let stride = proposed
                    .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                    .ok()
                    .and_then(|stride| usize::try_from(stride as i32).ok());
                return Ok(Self {
                    plane_height: (plane_height as usize).max(size.height() as usize),
                    stride,
                });
            }
        }
        Err(MediaError::Codec("pas de sortie NV12".into()))
    }

    /// Copie un tampon décodé, recadré à `size`.
    pub(super) fn read(
        &self,
        sample: &IMFSample,
        size: FrameSize,
    ) -> Result<VideoFrame, MediaError> {
        // SAFETY: tampon d'un échantillon vivant rendu par le MFT.
        let buffer = unsafe { sample.GetBufferByIndex(0) }.map_err(failed("GetBufferByIndex"))?;
        if let Ok(buffer_2d) = buffer.cast::<IMF2DBuffer2>() {
            return self.read_2d(&buffer_2d, size);
        }
        let mut data = std::ptr::null_mut();
        let mut length = 0u32;
        // SAFETY: verrou en lecture d'un tampon contigu ; la longueur
        // courante est rendue par le verrou ; déverrouillé ensuite.
        unsafe { buffer.Lock(&mut data, None, Some(&mut length)) }
            .map_err(failed("IMFMediaBuffer::Lock"))?;
        let pitch = self.stride.unwrap_or(size.width() as usize);
        let frame = if data.is_null() {
            Err(MediaError::Codec("tampon décodé vide".into()))
        } else {
            // SAFETY: `length` octets lisibles dans la mémoire verrouillée.
            let bytes = unsafe { std::slice::from_raw_parts(data.cast_const(), length as usize) };
            self.copy(bytes, pitch, size)
        };
        // SAFETY: équilibre le verrou réussi.
        let _ = unsafe { buffer.Unlock() };
        frame
    }

    /// Lit un tampon à accès 2D (pas des lignes rendu par le verrou).
    fn read_2d(&self, buffer: &IMF2DBuffer2, size: FrameSize) -> Result<VideoFrame, MediaError> {
        let (mut scanline, mut start) = (std::ptr::null_mut(), std::ptr::null_mut());
        let (mut pitch, mut length) = (0i32, 0u32);
        // SAFETY: verrou en lecture, qui rend aussi le début et la taille
        // du tampon ; déverrouillé avant de rendre la main.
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
                // SAFETY: `available` octets lisibles depuis `scanline`,
                // dans la mémoire verrouillée.
                let bytes = unsafe { std::slice::from_raw_parts(scanline.cast_const(), available) };
                self.copy(bytes, pitch, size)
            }
            _ => Err(MediaError::Codec("tampon décodé à l'envers ou vide".into())),
        };
        // SAFETY: équilibre le verrou réussi ; la tranche ne sert plus.
        let _ = unsafe { buffer.Unlock2D() };
        frame
    }

    /// Plans NV12 d'un tampon de pas `pitch` : luminance sur
    /// `plane_height` lignes, puis chrominance. Les bornes sont vérifiées
    /// par [`VideoFrame::from_planes`] et par les découpes ci-dessous.
    fn copy(&self, bytes: &[u8], pitch: usize, size: FrameSize) -> Result<VideoFrame, MediaError> {
        let short = || MediaError::Codec("tampon décodé trop court".into());
        let chroma_start = pitch.checked_mul(self.plane_height).ok_or_else(short)?;
        let luma = bytes.get(..chroma_start).ok_or_else(short)?;
        let chroma = bytes.get(chroma_start..).ok_or_else(short)?;
        VideoFrame::from_planes(
            size,
            ColorRange::Limited,
            Duration::ZERO,
            (luma, pitch),
            (chroma, pitch),
        )
    }
}

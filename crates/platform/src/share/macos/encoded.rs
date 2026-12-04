//! Image rendue par l'encodeur VideoToolbox (`CMSampleBuffer` AVCC, jeux
//! de paramètres dans sa description) → octets Annex B du réseau. Appelé
//! depuis le rappel de sortie de l'encodeur (pas un rappel audio).

use std::ptr::NonNull;

use disvoice_client_core::media::MediaError;
use objc2_core_media::{
    CMFormatDescription, CMSampleBuffer, CMVideoFormatDescriptionGetH264ParameterSetAtIndex,
};

use super::{cf, h264};

/// Image encodée (AVCC) → Annex B, avec SPS et PPS devant une IDR.
pub(crate) fn to_annex_b(sample: &CMSampleBuffer) -> Result<(Vec<u8>, bool), MediaError> {
    // SAFETY: lectures sur un tampon vivant ; objets rendus retenus.
    let (block, format) = unsafe { (sample.data_buffer(), sample.format_description()) };
    let block = block.ok_or(MediaError::Codec("image encodée sans données".into()))?;
    // SAFETY: bloc vivant.
    let len = unsafe { block.data_length() };
    let mut avcc = vec![0u8; len];
    if let Some(target) = NonNull::new(avcc.as_mut_ptr()) {
        // SAFETY: `avcc` fait exactement `len` octets inscriptibles.
        let status = unsafe { block.copy_data_bytes(0, len, target.cast()) };
        cf::check("CMBlockBufferCopyDataBytes", status)?;
    }
    let mut out = Vec::with_capacity(len + 64);
    let keyframe = h264::avcc_to_annex_b(
        &avcc,
        || {
            let format = format
                .as_deref()
                .ok_or(MediaError::Codec("image clé sans description".into()))?;
            parameter_sets(format)
        },
        &mut out,
    )?;
    Ok((out, keyframe))
}

/// SPS et PPS de la description d'un flux H.264.
fn parameter_sets(format: &CMFormatDescription) -> Result<Vec<&[u8]>, MediaError> {
    let mut count = 0usize;
    let mut header_len = 0i32;
    // SAFETY: description H.264 vivante ; pointeurs de sortie valides.
    let status = unsafe {
        CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
            format,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut count,
            &mut header_len,
        )
    };
    cf::check("GetH264ParameterSetAtIndex", status)?;
    if header_len as usize != h264::AVCC_LENGTH_BYTES {
        return Err(MediaError::Codec(format!(
            "en-tête NAL de {header_len} octets"
        )));
    }
    (0..count)
        .map(|index| {
            let mut pointer: *const u8 = std::ptr::null();
            let mut size = 0usize;
            // SAFETY: description vivante ; pointeurs de sortie valides.
            let status = unsafe {
                CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                    format,
                    index,
                    &mut pointer,
                    &mut size,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            cf::check("GetH264ParameterSetAtIndex", status)?;
            if pointer.is_null() {
                return Err(MediaError::Codec("jeu de paramètres vide".into()));
            }
            // SAFETY: `size` octets lisibles à `pointer`, possédés par
            // `format`, qui vit plus longtemps que la tranche rendue.
            Ok(unsafe { std::slice::from_raw_parts(pointer, size) })
        })
        .collect()
}

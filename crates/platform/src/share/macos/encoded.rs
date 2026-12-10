//! Frame returned by the VideoToolbox encoder (AVCC `CMSampleBuffer`, parameter
//! sets in its description) → network Annex B bytes. Called
//! from the encoder's output callback (not an audio callback).

use std::ptr::NonNull;

use disvoice_client_core::media::MediaError;
use objc2_core_media::{
    CMFormatDescription, CMSampleBuffer, CMVideoFormatDescriptionGetH264ParameterSetAtIndex,
};

use super::{cf, h264};

/// Encoded frame (AVCC) → Annex B, with SPS and PPS in front of an IDR.
pub(crate) fn to_annex_b(sample: &CMSampleBuffer) -> Result<(Vec<u8>, bool), MediaError> {
    // SAFETY: reads on a live buffer; returned objects retained.
    let (block, format) = unsafe { (sample.data_buffer(), sample.format_description()) };
    let block = block.ok_or(MediaError::Codec("image encodée sans données".into()))?;
    // SAFETY: live block.
    let len = unsafe { block.data_length() };
    let mut avcc = vec![0u8; len];
    if let Some(target) = NonNull::new(avcc.as_mut_ptr()) {
        // SAFETY: `avcc` is exactly `len` writable bytes.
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

/// SPS and PPS of an H.264 stream's description.
fn parameter_sets(format: &CMFormatDescription) -> Result<Vec<&[u8]>, MediaError> {
    let mut count = 0usize;
    let mut header_len = 0i32;
    // SAFETY: live H.264 description; valid output pointers.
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
            // SAFETY: live description; valid output pointers.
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
            // SAFETY: `size` bytes readable at `pointer`, owned by
            // `format`, which lives longer than the returned slice.
            Ok(unsafe { std::slice::from_raw_parts(pointer, size) })
        })
        .collect()
}

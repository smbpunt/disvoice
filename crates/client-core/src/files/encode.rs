//! Encoding of a prepared image (F239): in its own format, or in JPEG when
//! that is lighter for an opaque image which our rewriting made heavier
//! than the original or than the server's limit. Encoding writes no
//! metadata.

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::webp::WebPEncoder;
use image::{DynamicImage, ImageError};

/// Quality of a JPEG encoded again.
pub(crate) const JPEG_QUALITY: u8 = 90;

/// Format the client rewrites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Still {
    Png,
    Jpeg,
    Webp,
}

/// Did the rewriting keep the format?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Conversion {
    /// Same format as the original.
    Kept,
    /// Turned into a JPEG, lighter.
    ToJpeg,
}

/// Encoded image and its format.
pub(crate) struct Encoded {
    pub(crate) bytes: Vec<u8>,
    pub(crate) conversion: Conversion,
}

/// Encodes `image` in the format of its original; an opaque image whose
/// encoding exceeds `original` bytes or `max` bytes is also tried in JPEG,
/// and the lighter of both is kept. A translucent image is never turned
/// into a JPEG: the size limit refuses it if needed.
pub(crate) fn encode(
    image: &DynamicImage,
    still: Still,
    (original, max): (u64, u64),
) -> Result<Encoded, ImageError> {
    let kept = encode_as(image, still)?;
    let heavy = |bytes: &[u8]| bytes.len() as u64 > original || bytes.len() as u64 > max;
    if still == Still::Jpeg || !heavy(&kept) || !is_opaque(image) {
        return Ok(Encoded {
            bytes: kept,
            conversion: Conversion::Kept,
        });
    }
    let jpeg = encode_as(image, Still::Jpeg)?;
    Ok(if jpeg.len() < kept.len() {
        Encoded {
            bytes: jpeg,
            conversion: Conversion::ToJpeg,
        }
    } else {
        Encoded {
            bytes: kept,
            conversion: Conversion::Kept,
        }
    })
}

fn encode_as(image: &DynamicImage, still: Still) -> Result<Vec<u8>, ImageError> {
    let mut out = Vec::new();
    match still {
        Still::Png => image.write_with_encoder(PngEncoder::new(&mut out))?,
        Still::Jpeg => image
            .to_rgb8()
            .write_with_encoder(JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY))?,
        // The only WebP encoder of the `image` crate is lossless.
        Still::Webp if image.color().has_alpha() => image
            .to_rgba8()
            .write_with_encoder(WebPEncoder::new_lossless(&mut out))?,
        Still::Webp => image
            .to_rgb8()
            .write_with_encoder(WebPEncoder::new_lossless(&mut out))?,
    }
    Ok(out)
}

/// No pixel lets the background through.
pub(crate) fn is_opaque(image: &DynamicImage) -> bool {
    !image.color().has_alpha() || image.to_rgba8().pixels().all(|pixel| pixel.0[3] == u8::MAX)
}

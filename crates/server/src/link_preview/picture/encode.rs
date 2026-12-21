//! Reduction and re-encoding of decoded pixels (F388, F413): a PNG when
//! the picture has transparent pixels, a JPEG otherwise, never enlarged,
//! brought within a size in bytes by lowering the JPEG quality, then the
//! sides. The encoders write pixels only: no metadata, no profile, no
//! comment. The helpers are shared with the thumbnails of the drop folder
//! of the GIF library (`gifs::deposit::preview`).

use std::borrow::Cow;

use disvoice_protocol::PreviewPixels;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{ImageError, RgbImage, RgbaImage, imageops};

use super::{Encoded, PictureError, PictureFormat};

/// JPEG qualities tried in turn until a picture fits in its size (the
/// client's).
pub(crate) const JPEG_QUALITIES: [u8; 3] = [80, 60, 40];

/// Smallest longest side a picture is reduced to so that it fits in its
/// size, in pixels; at this side any picture fits.
const MIN_SIDE: u32 = 16;

/// Size of an image of `width` × `height` brought to `max` pixels on its
/// longest side, proportions kept, never enlarged, never zero.
pub(crate) fn fit(width: u32, height: u32, max: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= max {
        return (width, height);
    }
    let scale = |side: u32| -> u32 {
        let scaled =
            (u64::from(side) * u64::from(max) + u64::from(longest) / 2) / u64::from(longest);
        // At most `max`: it fits in a `u32`.
        u32::try_from(scaled).unwrap_or(max).max(1)
    };
    (scale(width), scale(height))
}

/// Has the image a pixel that is not fully opaque?
pub(crate) fn is_translucent(image: &RgbaImage) -> bool {
    image.pixels().any(|pixel| pixel.0[3] < u8::MAX)
}

/// Transparent pixels laid on white, for a JPEG.
pub(crate) fn flatten(image: &RgbaImage) -> RgbImage {
    RgbImage::from_fn(image.width(), image.height(), |x, y| {
        let [r, g, b, a] = image.get_pixel(x, y).0;
        let blend = |channel: u8| -> u8 {
            let alpha = u16::from(a);
            let mixed = (u16::from(channel) * alpha + 255 * (255 - alpha) + 127) / 255;
            // A weighted mean of two bytes is a byte.
            u8::try_from(mixed).unwrap_or(u8::MAX)
        };
        image::Rgb([blend(r), blend(g), blend(b)])
    })
}

/// The image as a PNG, pixels only.
pub(crate) fn encode_png(image: &RgbaImage) -> Result<Vec<u8>, ImageError> {
    let mut out = Vec::new();
    image.write_with_encoder(PngEncoder::new(&mut out))?;
    Ok(out)
}

/// The image as a JPEG of this quality, pixels only.
pub(crate) fn encode_jpeg(image: &RgbImage, quality: u8) -> Result<Vec<u8>, ImageError> {
    let mut out = Vec::new();
    image.write_with_encoder(JpegEncoder::new_with_quality(&mut out, quality))?;
    Ok(out)
}

/// `image` reduced to `max_side` pixels on its longest side and encoded
/// within `max_bytes`: lower JPEG qualities first, then smaller sides.
pub(super) fn encode_within(
    image: &RgbaImage,
    max_side: u32,
    max_bytes: u64,
) -> Result<Encoded, PictureError> {
    let mut side = max_side;
    loop {
        let (width, height) = fit(image.width(), image.height(), side);
        let small = if (width, height) == image.dimensions() {
            Cow::Borrowed(image)
        } else {
            Cow::Owned(imageops::thumbnail(image, width, height))
        };
        if let Some(encoded) = encode_fitting(&small, max_bytes)? {
            return Ok(encoded);
        }
        let longest = width.max(height);
        if longest <= MIN_SIDE {
            return Err(PictureError::Unencodable);
        }
        side = (longest / 10 * 7).max(MIN_SIDE);
    }
}

/// `image` as a PNG if it has transparent pixels, else as a JPEG of the
/// highest quality that fits, if one fits in `max_bytes`.
fn encode_fitting(image: &RgbaImage, max_bytes: u64) -> Result<Option<Encoded>, PictureError> {
    let fits = |bytes: &Vec<u8>| bytes.len() as u64 <= max_bytes;
    if is_translucent(image) {
        let png = encode_png(image).map_err(|_| PictureError::Unencodable)?;
        if !fits(&png) {
            return Ok(None);
        }
        return encoded(png, image, PictureFormat::Png).map(Some);
    }
    let flat = flatten(image);
    for quality in JPEG_QUALITIES {
        let jpeg = encode_jpeg(&flat, quality).map_err(|_| PictureError::Unencodable)?;
        if fits(&jpeg) {
            return encoded(jpeg, image, PictureFormat::Jpeg).map(Some);
        }
    }
    Ok(None)
}

fn encoded(
    bytes: Vec<u8>,
    image: &RgbaImage,
    format: PictureFormat,
) -> Result<Encoded, PictureError> {
    let side = |pixels: u32| PreviewPixels::new(u64::from(pixels));
    let (Ok(width), Ok(height)) = (side(image.width()), side(image.height())) else {
        return Err(PictureError::Unencodable);
    };
    Ok(Encoded {
        bytes,
        width,
        height,
        format,
    })
}

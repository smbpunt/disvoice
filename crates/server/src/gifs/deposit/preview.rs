//! Thumbnail of a GIF of the drop folder (F274), drawn from its first
//! frame, composed on its logical screen as a client composes it. Only the
//! drop folder is decoded by the server: whoever writes in it already
//! controls the server machine. Uploads and imports by the protocol are
//! never decoded here.
//!
//! Same thumbnail as a client makes (`client-core`, `files::thumbnail`):
//! 400 px on its longest side, never enlarged, a PNG when it has
//! transparent pixels, a JPEG otherwise, within the protocol's 256 KiB.
//! The GIF is read from any reader, never whole (`first_frame`): only the
//! first frame's pixels and the thumbnail are held. Pure functions, slow
//! on a large image: call them outside an async task.

use std::io::Read;

use disvoice_protocol::{MAX_THUMBNAIL_BYTES, PixelSize};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{DynamicImage, RgbImage, RgbaImage};

use super::first_frame::{
    MAX_DECODED_BYTES, MAX_DECODED_SIDE, MAX_DECODER_BYTES, MAX_METADATA_BYTES, first_frame,
};

/// Longest side of a thumbnail, in pixels (the client's, T75).
const THUMBNAIL_SIDE: u32 = 400;

/// JPEG qualities tried in turn until the thumbnail fits in 256 KiB (the
/// client's).
const JPEG_QUALITIES: [u8; 3] = [80, 60, 40];

/// What the first frame of a GIF gives.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Preview {
    /// Encoded thumbnail, at most 256 KiB.
    pub(crate) bytes: Vec<u8>,
    /// Width of the GIF (its logical screen).
    pub(crate) width: PixelSize,
    /// Height of the GIF (its logical screen).
    pub(crate) height: PixelSize,
}

impl std::fmt::Debug for Preview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (width, height) = (self.width.get(), self.height.get());
        write!(f, "Preview({width}×{height}, {} bytes)", self.bytes.len())
    }
}

/// Why a GIF keeps the placeholder thumbnail.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum Unusable {
    /// The decoder cannot read its first frame.
    #[error("first frame unreadable: {0}")]
    Unreadable(String),
    /// The sides of its screen or of its first frame are above what the
    /// server decodes, or zero.
    #[error(
        "{width}×{height} px, not decoded (at most {MAX_DECODED_SIDE} px a side and {MAX_DECODED_BYTES} bytes of pixels)"
    )]
    Dimensions {
        /// Width of the screen or of the frame.
        width: u32,
        /// Height of the screen or of the frame.
        height: u32,
    },
    /// Decoding its first frame on its screen would take these many bytes,
    /// above what the server allows.
    #[error("first frame would take {0} bytes to decode (at most {MAX_DECODER_BYTES})")]
    Memory(u64),
    /// Its metadata (XMP, ICC profile) is above what the decoder keeps.
    #[error("metadata above {MAX_METADATA_BYTES} bytes")]
    TooLarge,
    /// No thumbnail fits in 256 KiB, or it could not be encoded.
    #[error("no thumbnail could be made")]
    Thumbnail,
}

/// The thumbnail and dimensions of the GIF read from `gif`, drawn from
/// its first frame (`first_frame`, which bounds the memory taken).
pub(crate) fn preview<R: Read>(gif: R) -> Result<Preview, Unusable> {
    let screen = first_frame(gif)?;
    let bytes = thumbnail(&DynamicImage::ImageRgba8(screen.image))?;
    Ok(Preview {
        bytes,
        width: screen.width,
        height: screen.height,
    })
}

/// Thumbnail of `image`, as a client encodes it.
fn thumbnail(image: &DynamicImage) -> Result<Vec<u8>, Unusable> {
    let (width, height) = fit(image.width(), image.height(), THUMBNAIL_SIDE);
    let small = image.thumbnail_exact(width, height).to_rgba8();
    let fits = |bytes: &Vec<u8>| bytes.len() as u64 <= MAX_THUMBNAIL_BYTES;
    if is_translucent(&small) {
        let png = encode_png(&small)?;
        if fits(&png) {
            return Ok(png);
        }
    }
    let flat = flatten(&small);
    for quality in JPEG_QUALITIES {
        let jpeg = encode_jpeg(&flat, quality)?;
        if fits(&jpeg) {
            return Ok(jpeg);
        }
    }
    Err(Unusable::Thumbnail)
}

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

fn is_translucent(image: &RgbaImage) -> bool {
    image.pixels().any(|pixel| pixel.0[3] < u8::MAX)
}

/// Transparent pixels laid on white, for a JPEG.
fn flatten(image: &RgbaImage) -> RgbImage {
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

fn encode_png(image: &RgbaImage) -> Result<Vec<u8>, Unusable> {
    let mut out = Vec::new();
    image
        .write_with_encoder(PngEncoder::new(&mut out))
        .map_err(|_| Unusable::Thumbnail)?;
    Ok(out)
}

fn encode_jpeg(image: &RgbImage, quality: u8) -> Result<Vec<u8>, Unusable> {
    let mut out = Vec::new();
    image
        .write_with_encoder(JpegEncoder::new_with_quality(&mut out, quality))
        .map_err(|_| Unusable::Thumbnail)?;
    Ok(out)
}

#[cfg(test)]
#[path = "preview_tests.rs"]
mod tests;

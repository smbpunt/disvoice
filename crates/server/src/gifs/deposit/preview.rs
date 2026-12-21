//! Thumbnail of a GIF of the drop folder (F274), drawn from its first
//! frame, composed on its logical screen as a client composes it. Whoever
//! writes in the drop folder already controls the server machine; the
//! pictures of the link previews (`link_preview::picture`), the other
//! images the server decodes, come from any site and have their own
//! bounds. Uploads and imports by the protocol are never decoded.
//!
//! Same thumbnail as a client makes (`client-core`, `files::thumbnail`):
//! 400 px on its longest side, never enlarged, a PNG when it has
//! transparent pixels, a JPEG otherwise, within the protocol's 256 KiB.
//! The GIF is read from any reader, never whole (`first_frame`): only the
//! first frame's pixels and the thumbnail are held. Pure functions, slow
//! on a large image: call them outside an async task.

use std::io::Read;

use disvoice_protocol::{MAX_THUMBNAIL_BYTES, PixelSize};
use image::DynamicImage;

use super::first_frame::{
    MAX_DECODED_BYTES, MAX_DECODED_SIDE, MAX_DECODER_BYTES, MAX_METADATA_BYTES, first_frame,
};
use crate::link_preview::picture::encode::{
    JPEG_QUALITIES, encode_jpeg, encode_png, fit, flatten, is_translucent,
};

/// Longest side of a thumbnail, in pixels (the client's, T75).
const THUMBNAIL_SIDE: u32 = 400;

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
        let png = encode_png(&small).map_err(|_| Unusable::Thumbnail)?;
        if fits(&png) {
            return Ok(png);
        }
    }
    let flat = flatten(&small);
    for quality in JPEG_QUALITIES {
        let jpeg = encode_jpeg(&flat, quality).map_err(|_| Unusable::Thumbnail)?;
        if fits(&jpeg) {
            return Ok(jpeg);
        }
    }
    Err(Unusable::Thumbnail)
}

#[cfg(test)]
#[path = "preview_tests.rs"]
mod tests;

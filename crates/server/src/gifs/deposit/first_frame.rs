//! First frame of a GIF of the drop folder (F274), composed on its logical
//! screen by the code shared with the link previews
//! (`link_preview::picture`), under the bounds of the drop folder: the
//! screen and the frame each within `MAX_DECODED_SIDE` a side and
//! `MAX_DECODED_BYTES` of pixels, the screen, the frame's own buffer and
//! the indices together within `MAX_DECODER_BYTES`, each metadata within
//! `MAX_METADATA_BYTES`, all decided before any pixel.
//!
//! Nothing after the first frame is read. Pure: any reader, no disk.

use std::io::Read;

use disvoice_protocol::PixelSize;
use image::RgbaImage;

pub(crate) use crate::link_preview::picture::gif_frame::MAX_METADATA_BYTES;
#[cfg(test)]
use crate::link_preview::picture::gif_frame::Placement;
use crate::link_preview::picture::gif_frame::{
    BYTES_PER_PIXEL, FrameEnd, GifBounds, GifError, read_start,
};

use super::preview::Unusable;

/// Longest side of a GIF, or of its first frame, the server decodes, in
/// pixels: the largest image a client decodes for its viewer.
pub(crate) const MAX_DECODED_SIDE: u32 = 8_192;

/// Most pixels, in bytes once decoded (RGBA), of the logical screen of a
/// GIF the server decodes, and of its first frame: 32 MiB, a 4,096 ×
/// 2,048 GIF.
pub(crate) const MAX_DECODED_BYTES: u64 = 32 * 1024 * 1024;

/// Most memory the pixels of a decoding take: screen, frame and indices,
/// 64 MiB.
pub(crate) const MAX_DECODER_BYTES: u64 = 64 * 1024 * 1024;

/// The bounds of the drop folder.
const BOUNDS: GifBounds = GifBounds {
    max_side: MAX_DECODED_SIDE,
    max_pixels: MAX_DECODED_BYTES / BYTES_PER_PIXEL,
    max_decoder_bytes: MAX_DECODER_BYTES,
};

/// The first frame composed on the logical screen, of the GIF's sides.
pub(crate) struct Screen {
    /// The composed pixels.
    pub(crate) image: RgbaImage,
    /// Width of the GIF.
    pub(crate) width: PixelSize,
    /// Height of the GIF.
    pub(crate) height: PixelSize,
}

impl From<GifError> for Unusable {
    fn from(error: GifError) -> Self {
        match error {
            GifError::Unreadable(reason) => Unusable::Unreadable(reason),
            GifError::Dimensions { width, height } => Unusable::Dimensions { width, height },
            GifError::Memory(bytes) => Unusable::Memory(bytes),
            GifError::TooLarge => Unusable::TooLarge,
        }
    }
}

/// May an image of these sides be decoded? Both sides between 1 and
/// `MAX_DECODED_SIDE`, its pixels within `MAX_DECODED_BYTES`.
pub(crate) fn decodable(width: u32, height: u32) -> Result<(PixelSize, PixelSize), Unusable> {
    BOUNDS.decodable(width, height)?;
    let (Ok(width_size), Ok(height_size)) = (
        PixelSize::new(u64::from(width)),
        PixelSize::new(u64::from(height)),
    ) else {
        return Err(Unusable::Dimensions { width, height });
    };
    Ok((width_size, height_size))
}

/// Bytes the pixels of decoding `frame` on a screen of sides `screen`
/// take, if within `MAX_DECODER_BYTES`; both must be `decodable`. Checked
/// by `first_frame` through the shared code; kept for its tests.
#[cfg(test)]
pub(crate) fn affordable(screen: (u32, u32), frame: Placement) -> Result<u64, Unusable> {
    Ok(BOUNDS.affordable(screen, frame)?)
}

/// The first frame of the GIF read from `gif`, composed on its screen.
pub(crate) fn first_frame<R: Read>(gif: R) -> Result<Screen, Unusable> {
    let start = read_start(gif, &BOUNDS)?;
    let (width, height) = start.screen();
    let (width, height) = decodable(width, height)?;
    let image = start.decode(FrameEnd::Ignored)?;
    Ok(Screen {
        image,
        width,
        height,
    })
}

#[cfg(test)]
#[path = "first_frame_tests.rs"]
mod tests;

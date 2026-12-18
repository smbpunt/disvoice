//! First frame of a GIF of the drop folder (F274), composed on its logical
//! screen: laid at its offset, its transparent pixels and the rest of the
//! screen transparent, the part outside the screen cut off, interlaced
//! rows put back in place. The memory it takes is decided before any
//! pixel, on the sides the GIF announces:
//!
//! - the screen and the frame each within `MAX_DECODED_SIDE` a side and
//!   `MAX_DECODED_BYTES` of pixels (the frame's bound also bounds the time
//!   spent decoding it);
//! - the screen (4 bytes a pixel), the frame's own buffer unless it covers
//!   the screen exactly (4 bytes a pixel) and the indices the `gif` crate
//!   decodes first (1 byte a pixel), together within `MAX_DECODER_BYTES`;
//! - the metadata the `gif` crate keeps while reading (XMP, ICC profile)
//!   bounded by its memory limit, `MAX_METADATA_BYTES` each.
//!
//! Nothing after the first frame is read. Pure: any reader, no disk.

use std::io::Read;
use std::num::NonZeroU64;

use disvoice_protocol::PixelSize;
use gif::{ColorOutput, DecodeOptions, DecodingError, Frame, MemoryLimit};
use image::RgbaImage;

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

/// Most bytes of each metadata the `gif` crate keeps while reading (XMP,
/// ICC profile): its memory limit, 1 MiB.
pub(crate) const MAX_METADATA_BYTES: u64 = 1024 * 1024;

/// The memory limit handed to the `gif` crate.
const METADATA_LIMIT: NonZeroU64 = match NonZeroU64::new(MAX_METADATA_BYTES) {
    Some(limit) => limit,
    None => NonZeroU64::MIN,
};

/// Bytes a decoded pixel takes (RGBA).
const BYTES_PER_PIXEL: u64 = 4;

/// Bytes a pixel takes as an index, before its colour.
const INDEX_BYTES: u64 = 1;

/// The first frame composed on the logical screen, of the GIF's sides.
pub(crate) struct Screen {
    /// The composed pixels.
    pub(crate) image: RgbaImage,
    /// Width of the GIF.
    pub(crate) width: PixelSize,
    /// Height of the GIF.
    pub(crate) height: PixelSize,
}

fn pixels(width: u32, height: u32) -> u64 {
    u64::from(width) * u64::from(height)
}

/// May an image of these sides be decoded? Both sides between 1 and
/// `MAX_DECODED_SIDE`, its pixels within `MAX_DECODED_BYTES`.
pub(crate) fn decodable(width: u32, height: u32) -> Result<(PixelSize, PixelSize), Unusable> {
    let refused = Unusable::Dimensions { width, height };
    let bytes = pixels(width, height).saturating_mul(BYTES_PER_PIXEL);
    if width > MAX_DECODED_SIDE || height > MAX_DECODED_SIDE || bytes > MAX_DECODED_BYTES {
        return Err(refused);
    }
    let (Ok(width), Ok(height)) = (
        PixelSize::new(u64::from(width)),
        PixelSize::new(u64::from(height)),
    ) else {
        return Err(refused);
    };
    Ok((width, height))
}

/// Place of the first frame on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Placement {
    /// Offset from the left of the screen.
    pub(crate) left: u32,
    /// Offset from the top of the screen.
    pub(crate) top: u32,
    /// Width of the frame.
    pub(crate) width: u32,
    /// Height of the frame.
    pub(crate) height: u32,
}

impl Placement {
    fn of(frame: &Frame<'_>) -> Self {
        Self {
            left: u32::from(frame.left),
            top: u32::from(frame.top),
            width: u32::from(frame.width),
            height: u32::from(frame.height),
        }
    }

    /// Does the frame cover a screen of these sides exactly? It is then
    /// decoded straight onto it.
    fn covers(&self, (width, height): (u32, u32)) -> bool {
        (self.left, self.top, self.width, self.height) == (0, 0, width, height)
    }
}

/// Bytes the pixels of decoding `frame` on a screen of sides `screen`
/// take, if within `MAX_DECODER_BYTES`; both must be `decodable`.
pub(crate) fn affordable(screen: (u32, u32), frame: Placement) -> Result<u64, Unusable> {
    let own_buffer = if frame.covers(screen) {
        0
    } else {
        BYTES_PER_PIXEL
    };
    let screen_bytes = pixels(screen.0, screen.1) * BYTES_PER_PIXEL;
    let frame_bytes = pixels(frame.width, frame.height) * (INDEX_BYTES + own_buffer);
    let bytes = screen_bytes.saturating_add(frame_bytes);
    if bytes > MAX_DECODER_BYTES {
        return Err(Unusable::Memory(bytes));
    }
    Ok(bytes)
}

fn unusable(error: DecodingError) -> Unusable {
    // `DecodingError` is non-exhaustive: only the memory cases are told
    // apart, every other error makes the GIF unreadable.
    if matches!(
        error,
        DecodingError::MemoryLimit | DecodingError::OutOfMemory
    ) {
        Unusable::TooLarge
    } else {
        Unusable::Unreadable(error.to_string())
    }
}

/// The first frame of the GIF read from `gif`, composed on its screen.
pub(crate) fn first_frame<R: Read>(gif: R) -> Result<Screen, Unusable> {
    let mut options = DecodeOptions::new();
    options.set_color_output(ColorOutput::RGBA);
    options.set_memory_limit(MemoryLimit::Bytes(METADATA_LIMIT));
    let mut decoder = options.read_info(gif).map_err(unusable)?;
    let sides = (u32::from(decoder.width()), u32::from(decoder.height()));
    let (width, height) = decodable(sides.0, sides.1)?;
    let first = decoder.next_frame_info().map_err(unusable)?;
    let no_frame = || Unusable::Unreadable("no frame".to_owned());
    let placement = first.map(Placement::of).ok_or_else(no_frame)?;
    decodable(placement.width, placement.height)?;
    affordable(sides, placement)?;
    let mut screen = RgbaImage::new(sides.0, sides.1);
    if placement.covers(sides) {
        decoder.read_into_buffer(&mut screen).map_err(unusable)?;
    } else {
        let mut frame = RgbaImage::new(placement.width, placement.height);
        decoder.read_into_buffer(&mut frame).map_err(unusable)?;
        lay(&mut screen, &frame, placement);
    }
    Ok(Screen {
        image: screen,
        width,
        height,
    })
}

/// Lays `frame`, placed at `placement`, on `screen`; what falls outside the
/// screen is cut off.
fn lay(screen: &mut RgbaImage, frame: &RgbaImage, placement: Placement) {
    for (x, y, pixel) in frame.enumerate_pixels() {
        let (Some(x), Some(y)) = (placement.left.checked_add(x), placement.top.checked_add(y))
        else {
            continue;
        };
        if x < screen.width() && y < screen.height() {
            screen.put_pixel(x, y, *pixel);
        }
    }
}

#[cfg(test)]
#[path = "first_frame_tests.rs"]
mod tests;

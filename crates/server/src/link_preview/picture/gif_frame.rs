//! First frame of a GIF, composed on its logical screen: laid at its
//! offset, its transparent pixels and the rest of the screen transparent,
//! the part outside the screen cut off, interlaced rows put back in place.
//! Shared by the drop folder of the GIF library (F274) and the link
//! previews (F386), each with its own bounds (`GifBounds`).
//!
//! The memory it takes is decided before any pixel, on the sides the GIF
//! announces (`read_start`):
//!
//! - the screen and the frame each within `max_side` a side and
//!   `max_pixels` (the frame's bound also bounds the time spent decoding
//!   it);
//! - the screen (4 bytes a pixel), the frame's own buffer unless it covers
//!   the screen exactly (4 bytes a pixel) and the indices the `gif` crate
//!   decodes first (1 byte a pixel), together within `max_decoder_bytes`;
//! - the metadata the `gif` crate keeps while reading (XMP, ICC profile)
//!   bounded by its memory limit, `MAX_METADATA_BYTES` each.
//!
//! Nothing after the first frame is decoded. Pure: any reader, no disk.

use std::io::Read;
use std::num::NonZeroU64;

use gif::{ColorOutput, DecodeOptions, Decoder, DecodingError, Frame, MemoryLimit};
use image::RgbaImage;

/// Most bytes of each metadata the `gif` crate keeps while reading (XMP,
/// ICC profile): its memory limit, 1 MiB.
pub(crate) const MAX_METADATA_BYTES: u64 = 1024 * 1024;

/// The memory limit handed to the `gif` crate.
const METADATA_LIMIT: NonZeroU64 = match NonZeroU64::new(MAX_METADATA_BYTES) {
    Some(limit) => limit,
    None => NonZeroU64::MIN,
};

/// Bytes a decoded pixel takes (RGBA).
pub(crate) const BYTES_PER_PIXEL: u64 = 4;

/// Bytes a pixel takes as an index, before its colour.
const INDEX_BYTES: u64 = 1;

/// What a GIF may announce to be decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GifBounds {
    /// Longest side of the screen and of the first frame, in pixels.
    pub(crate) max_side: u32,
    /// Most pixels of the screen, and of the first frame.
    pub(crate) max_pixels: u64,
    /// Most bytes the pixels of a decoding take: screen, frame and indices.
    pub(crate) max_decoder_bytes: u64,
}

/// Why the first frame of a GIF is not decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GifError {
    /// The decoder cannot read it; the decoder's words, never logged for a
    /// link preview.
    Unreadable(String),
    /// The sides of the screen or of the first frame are above the bounds,
    /// or zero.
    Dimensions {
        /// Width of the screen or of the frame.
        width: u32,
        /// Height of the screen or of the frame.
        height: u32,
    },
    /// Decoding the first frame on its screen would take these many bytes,
    /// above the bounds.
    Memory(u64),
    /// Its metadata (XMP, ICC profile) is above what the decoder keeps.
    TooLarge,
}

impl From<DecodingError> for GifError {
    fn from(error: DecodingError) -> Self {
        // `DecodingError` is non-exhaustive: only the memory cases are told
        // apart, every other error makes the GIF unreadable.
        if matches!(
            error,
            DecodingError::MemoryLimit | DecodingError::OutOfMemory
        ) {
            GifError::TooLarge
        } else {
            GifError::Unreadable(error.to_string())
        }
    }
}

/// Whether the end of the first frame's data must be read (F414): a
/// first frame whose pixels are all there but whose data is cut short is
/// then refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FrameEnd {
    /// Its pixels are enough.
    Ignored,
    /// Its data must end as a GIF ends a frame.
    Required,
}

fn pixels(width: u32, height: u32) -> u64 {
    u64::from(width) * u64::from(height)
}

impl GifBounds {
    /// May an image of these sides be decoded? Both sides between 1 and
    /// `max_side`, its pixels within `max_pixels`.
    pub(crate) fn decodable(&self, width: u32, height: u32) -> Result<(), GifError> {
        let within = width >= 1
            && height >= 1
            && width <= self.max_side
            && height <= self.max_side
            && pixels(width, height) <= self.max_pixels;
        if within {
            Ok(())
        } else {
            Err(GifError::Dimensions { width, height })
        }
    }

    /// Bytes the pixels of decoding `frame` on a screen of sides `screen`
    /// take, if within `max_decoder_bytes`; both must be `decodable`.
    pub(crate) fn affordable(&self, screen: (u32, u32), frame: Placement) -> Result<u64, GifError> {
        let own_buffer = if frame.covers(screen) {
            0
        } else {
            BYTES_PER_PIXEL
        };
        let screen_bytes = pixels(screen.0, screen.1).saturating_mul(BYTES_PER_PIXEL);
        let frame_bytes =
            pixels(frame.width, frame.height).saturating_mul(INDEX_BYTES + own_buffer);
        let bytes = screen_bytes.saturating_add(frame_bytes);
        if bytes > self.max_decoder_bytes {
            return Err(GifError::Memory(bytes));
        }
        Ok(bytes)
    }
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

/// A GIF whose screen and first frame were read and found within the
/// bounds: only what is built here may be decoded.
pub(crate) struct GifStart<R: Read> {
    decoder: Decoder<R>,
    screen: (u32, u32),
    placement: Placement,
}

/// Reads the header of the GIF from `gif` and the description of its
/// first frame, and checks them against `bounds`; no pixel is decoded.
pub(crate) fn read_start<R: Read>(gif: R, bounds: &GifBounds) -> Result<GifStart<R>, GifError> {
    let mut options = DecodeOptions::new();
    options.set_color_output(ColorOutput::RGBA);
    options.set_memory_limit(MemoryLimit::Bytes(METADATA_LIMIT));
    let mut decoder = options.read_info(gif)?;
    let screen = (u32::from(decoder.width()), u32::from(decoder.height()));
    bounds.decodable(screen.0, screen.1)?;
    let first = decoder.next_frame_info()?;
    let no_frame = || GifError::Unreadable("no frame".to_owned());
    let placement = first.map(Placement::of).ok_or_else(no_frame)?;
    bounds.decodable(placement.width, placement.height)?;
    bounds.affordable(screen, placement)?;
    Ok(GifStart {
        decoder,
        screen,
        placement,
    })
}

impl<R: Read> GifStart<R> {
    /// Sides of the logical screen.
    pub(crate) fn screen(&self) -> (u32, u32) {
        self.screen
    }

    /// The first frame composed on the screen.
    pub(crate) fn decode(mut self, end: FrameEnd) -> Result<RgbaImage, GifError> {
        let (width, height) = self.screen;
        let mut screen = RgbaImage::new(width, height);
        if self.placement.covers(self.screen) {
            self.decoder.read_into_buffer(&mut screen)?;
        } else {
            let mut frame = RgbaImage::new(self.placement.width, self.placement.height);
            self.decoder.read_into_buffer(&mut frame)?;
            lay(&mut screen, &frame, self.placement);
        }
        match end {
            FrameEnd::Ignored => {}
            // Moving to what follows reads the rest of the first frame's
            // data: cut short, it fails.
            FrameEnd::Required => {
                self.decoder.next_frame_info()?;
            }
        }
        Ok(screen)
    }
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

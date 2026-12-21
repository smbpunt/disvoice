//! Decoding of a picture of a link preview (F411, F412, F414), in two
//! steps. `check` reads the kind on the first bytes and the header, and
//! bounds what the decoding will take before any pixel: a `Checked` is
//! only built within the bounds, and `decode` takes nothing else. Then
//! `reencode` orients, reduces and re-encodes (F413).
//!
//! The bounds are computed on the sides and the colour type the header
//! announces (choice P3: the allocation limit of `image` does not bound the
//! decoders' own buffers):
//!
//! - at most `MAX_SIDE` pixels a side and `MAX_PIXELS` pixels: at that
//!   size the prototype (T140) measured at most 106 MiB taken by the worst
//!   decoding, a progressive CMYK JPEG, decoded, reduced and re-encoded;
//! - at most `MAX_DECODED_BYTES` for the decoded pixels at their depth plus
//!   their 8-bit RGBA copy, both held while converting: a 16-bit RGBA PNG
//!   of 2,828 × 2,828 pixels (12 bytes a pixel) is refused;
//! - the decoders' allocation limit on top (`MAX_DECODER_ALLOC`), and for a
//!   GIF its own bounds (`gif_frame`).
//!
//! Pure: any reader, no disk, slow on a large picture: called on a blocking
//! thread (`worker`).

use std::io::{BufRead, Cursor, Read, Seek, SeekFrom};

use disvoice_protocol::{
    MAX_PREVIEW_PICTURE_PIXELS, MAX_PREVIEW_THUMBNAIL_PIXELS, MAX_THUMBNAIL_BYTES,
};
use image::metadata::Orientation;
use image::{
    ColorType, DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader, Limits, RgbaImage,
    imageops,
};

use super::encode::{encode_within, fit};
use super::gif_frame::{FrameEnd, GifBounds, GifError, GifStart, read_start};
use super::jpeg_end::jpeg_until_end;
use super::signature::PictureKind;
use super::webp_chunks::check_chunks;
use super::{MAX_PICTURE_BYTES, Output, PictureError, Usage};
use crate::files::SIGNATURE_BYTES;

/// Longest side of a picture decoded, in pixels.
pub(super) const MAX_SIDE: u32 = 8_192;

/// Most pixels of a picture decoded: 8 million (choice P2).
pub(super) const MAX_PIXELS: u64 = 8_000_000;

/// Most bytes of the decoded pixels, at their depth and in 8-bit RGBA:
/// 64 MiB.
pub(super) const MAX_DECODED_BYTES: u64 = 64 * 1024 * 1024;

/// Allocation limit handed to the decoders of `image`.
const MAX_DECODER_ALLOC: u64 = MAX_DECODED_BYTES;

/// Bytes of a pixel in 8-bit RGBA.
const RGBA_BYTES: u64 = 4;

/// Longest side of a thumbnail (F388).
const THUMBNAIL_SIDE: u32 = MAX_PREVIEW_THUMBNAIL_PIXELS as u32;

/// Longest side of a displayed picture (F388).
const PICTURE_SIDE: u32 = MAX_PREVIEW_PICTURE_PIXELS as u32;

/// The bounds of a GIF: those of every picture, the screen, the frame and
/// the indices together within the decoded size.
const GIF_BOUNDS: GifBounds = GifBounds {
    max_side: MAX_SIDE,
    max_pixels: MAX_PIXELS,
    max_decoder_bytes: MAX_DECODED_BYTES,
};

/// A picture whose header was read and found within the bounds: only what
/// is built by `check` may be decoded.
pub(super) enum Checked<R: Read> {
    /// A PNG, JPEG or WebP, and its EXIF orientation.
    Still {
        /// The decoder, positioned after the header.
        decoder: Box<dyn ImageDecoder>,
        /// How its pixels are turned to be seen upright.
        orientation: Orientation,
    },
    /// A GIF.
    Gif(Box<GifStart<R>>),
}

/// The decoded pixels, as stored, and how to turn them upright.
pub(super) struct Decoded {
    pixels: RgbaImage,
    orientation: Orientation,
}

/// Reads the kind and the header of the picture from `reader` and checks
/// them against the bounds; no pixel is decoded.
pub(super) fn check<R>(mut reader: R) -> Result<Checked<R>, PictureError>
where
    R: BufRead + Seek + 'static,
{
    let kind = kind(&mut reader)?;
    match kind {
        PictureKind::Gif => {
            let start = read_start(reader, &GIF_BOUNDS).map_err(from_gif)?;
            Ok(Checked::Gif(Box::new(start)))
        }
        PictureKind::Jpeg => {
            let jpeg = jpeg_until_end(reader)?;
            still(Cursor::new(jpeg), ImageFormat::Jpeg)
        }
        PictureKind::Png => still(reader, ImageFormat::Png),
        PictureKind::Webp => {
            check_chunks(&mut reader)?;
            still(reader, ImageFormat::WebP)
        }
    }
}

/// Kind of the picture, on its first bytes; the reader is put back at its
/// start.
fn kind(reader: &mut (impl Read + Seek)) -> Result<PictureKind, PictureError> {
    let mut first = Vec::with_capacity(SIGNATURE_BYTES);
    let file = |error: std::io::Error| PictureError::File(error.kind());
    let wanted = SIGNATURE_BYTES as u64;
    reader.take(wanted).read_to_end(&mut first).map_err(file)?;
    reader.seek(SeekFrom::Start(0)).map_err(file)?;
    PictureKind::of(&first).ok_or(PictureError::NotAPicture)
}

fn still<R, S>(reader: S, format: ImageFormat) -> Result<Checked<R>, PictureError>
where
    R: Read,
    S: BufRead + Seek + 'static,
{
    let mut reader = ImageReader::with_format(reader, format);
    // The sides are bounded right after, by `within_bounds`, which tells
    // them in its refusal.
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_DECODER_ALLOC);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(from_image)?;
    let (width, height) = decoder.dimensions();
    within_bounds(width, height, decoder.color_type())?;
    // An unreadable EXIF block leaves the pixels as they are stored.
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    Ok(Checked::Still {
        decoder: Box::new(decoder),
        orientation,
    })
}

/// Are these sides within the bounds of F412: 1 to `MAX_SIDE` pixels a
/// side, `MAX_PIXELS` pixels?
pub(super) fn sides_within(width: u32, height: u32) -> Result<(), PictureError> {
    let pixels = u64::from(width) * u64::from(height);
    let sides = width >= 1 && height >= 1 && width <= MAX_SIDE && height <= MAX_SIDE;
    if !sides || pixels > MAX_PIXELS {
        return Err(PictureError::Dimensions { width, height });
    }
    Ok(())
}

/// Are these sides, at this colour type, within the bounds of F412?
pub(super) fn within_bounds(width: u32, height: u32, color: ColorType) -> Result<(), PictureError> {
    sides_within(width, height)?;
    let bytes = decoded_bytes(u64::from(width) * u64::from(height), color);
    if bytes > MAX_DECODED_BYTES {
        return Err(PictureError::Memory(bytes));
    }
    Ok(())
}

/// Bytes of `pixels` decoded at `color`, plus their 8-bit RGBA copy unless
/// they already are.
fn decoded_bytes(pixels: u64, color: ColorType) -> u64 {
    let depth = pixels * u64::from(color.bytes_per_pixel());
    let copy = if color == ColorType::Rgba8 {
        0
    } else {
        pixels * RGBA_BYTES
    };
    depth + copy
}

/// The pixels of a checked picture: for an animated one, its first frame.
pub(super) fn decode<R: Read>(checked: Checked<R>) -> Result<Decoded, PictureError> {
    match checked {
        Checked::Still {
            decoder,
            orientation,
        } => {
            let image = DynamicImage::from_decoder(decoder).map_err(from_image)?;
            Ok(Decoded {
                pixels: image.into_rgba8(),
                orientation,
            })
        }
        Checked::Gif(start) => Ok(Decoded {
            pixels: start.decode(FrameEnd::Required).map_err(from_gif)?,
            orientation: Orientation::NoTransforms,
        }),
    }
}

/// The pictures wanted for `usage`, upright, reduced and re-encoded (F388,
/// F413). The pixels are reduced first, then turned: a square bound does
/// not depend on the orientation.
pub(super) fn reencode(decoded: Decoded, usage: Usage) -> Result<Output, PictureError> {
    let Decoded {
        pixels,
        orientation,
    } = decoded;
    match usage {
        Usage::Card => {
            let small = upright(reduced(pixels, THUMBNAIL_SIDE), orientation);
            let thumbnail = encode_within(&small, THUMBNAIL_SIDE, MAX_THUMBNAIL_BYTES)?;
            Ok(Output::Card(thumbnail))
        }
        Usage::DirectLink => {
            let large = upright(reduced(pixels, PICTURE_SIDE), orientation);
            let picture = encode_within(&large, PICTURE_SIDE, MAX_PICTURE_BYTES)?;
            let thumbnail = encode_within(&large, THUMBNAIL_SIDE, MAX_THUMBNAIL_BYTES)?;
            Ok(Output::DirectLink { thumbnail, picture })
        }
    }
}

/// `pixels` brought to `side` pixels on their longest side, never enlarged.
fn reduced(pixels: RgbaImage, side: u32) -> RgbaImage {
    let (width, height) = fit(pixels.width(), pixels.height(), side);
    if (width, height) == pixels.dimensions() {
        return pixels;
    }
    imageops::thumbnail(&pixels, width, height)
}

fn upright(pixels: RgbaImage, orientation: Orientation) -> RgbaImage {
    let mut image = DynamicImage::ImageRgba8(pixels);
    image.apply_orientation(orientation);
    image.into_rgba8()
}

/// The words of `image` are dropped: a failure is logged without them.
fn from_image(error: ImageError) -> PictureError {
    match error {
        ImageError::Limits(_) => PictureError::TooLarge,
        ImageError::Decoding(_)
        | ImageError::Encoding(_)
        | ImageError::Parameter(_)
        | ImageError::Unsupported(_)
        | ImageError::IoError(_) => PictureError::Unreadable,
    }
}

/// The words of `gif` are dropped: a failure is logged without them.
fn from_gif(error: GifError) -> PictureError {
    match error {
        GifError::Unreadable(_) => PictureError::Unreadable,
        GifError::Dimensions { width, height } => PictureError::Dimensions { width, height },
        GifError::Memory(bytes) => PictureError::Memory(bytes),
        GifError::TooLarge => PictureError::TooLarge,
    }
}

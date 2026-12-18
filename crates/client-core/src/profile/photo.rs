//! Preparation of a profile picture (F297, F298): PNG, JPEG or WebP
//! recognised by the first bytes of the file, 2 MiB at most; decoded,
//! cropped to a square around its centre, reduced to 256 px (never
//! enlarged), turned upright by its EXIF orientation and encoded again,
//! which leaves every metadata behind: PNG if it has transparency, JPEG
//! otherwise, the quality then the side lowered until it fits in 256 KiB
//! (P2). Pure functions on bytes, slow on a large image: call them on a
//! blocking thread. Only the encoded bytes outlive the call.

use std::io::{Cursor, Read as _};
use std::path::Path;
use std::sync::Arc;

use disvoice_protocol::{
    AvatarFormat, AvatarPixels, ImageFormat, MAX_AVATAR_BYTES, MAX_AVATAR_PIXELS,
};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageReader};

use crate::files::encode::is_opaque;
use crate::files::picture::{fits_in_memory, sniff};

/// Heaviest file accepted before its preparation (F297): 2 MiB.
pub(crate) const MAX_PHOTO_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// Qualities of the JPEG tried in turn, at each side.
const JPEG_QUALITIES: [u8; 6] = [90, 80, 70, 60, 50, 40];

/// Step of the side when no encoding fits in 256 KiB.
const SIDE_STEP: u32 = 32;

/// Why a chosen file does not become a profile picture: nothing is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum PhotoRefusal {
    /// A GIF, animated or not (F297).
    #[error("GIF refused as a profile picture")]
    Gif,
    /// More than 2 MiB (F297).
    #[error("file above 2 MiB")]
    TooHeavy,
    /// Unreadable, truncated, or neither PNG, JPEG nor WebP (F297).
    #[error("not a PNG, JPEG or WebP image")]
    NotAnImage,
    /// Its decoded pixels would exceed what the client holds in memory.
    #[error("decoded image above 256 MiB")]
    TooManyPixels,
    /// The encoder failed, or nothing fits in 256 KiB.
    #[error("profile picture could not be encoded")]
    Encoding,
}

/// A prepared picture, ready to be shown then sent.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct PreparedPhoto {
    /// Encoded bytes, without metadata.
    pub(crate) bytes: Arc<[u8]>,
    /// PNG or JPEG.
    pub(crate) format: AvatarFormat,
    /// Side of the square.
    pub(crate) side: AvatarPixels,
}

impl std::fmt::Debug for PreparedPhoto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let side = self.side.get();
        let length = self.bytes.len();
        write!(
            f,
            "PreparedPhoto({:?}, {side} px, {length} bytes)",
            self.format
        )
    }
}

/// Reads the file at `path`, 2 MiB at most, and prepares it. Blocking.
pub(crate) fn read_photo(path: &Path) -> Result<PreparedPhoto, PhotoRefusal> {
    let file = std::fs::File::open(path).map_err(|_| PhotoRefusal::NotAnImage)?;
    let mut bytes = Vec::new();
    // One byte more than the limit says the file is above it, without
    // reading the rest.
    file.take(MAX_PHOTO_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| PhotoRefusal::NotAnImage)?;
    prepare_photo(&bytes)
}

/// Prepares the bytes of a chosen file (F297, F298).
pub(crate) fn prepare_photo(bytes: &[u8]) -> Result<PreparedPhoto, PhotoRefusal> {
    if bytes.len() as u64 > MAX_PHOTO_FILE_BYTES {
        return Err(PhotoRefusal::TooHeavy);
    }
    let (decoded, orientation) = decode(bytes, SourceFormat::of(bytes)?)?;
    // Cropped then reduced before being turned: the centre of a square
    // does not move when it turns, and the turn copies only the small
    // image. The large one is dropped here.
    let mut square = reduce(crop(decoded));
    square.apply_orientation(orientation);
    encode(&square)
}

/// The formats a chosen file may have (F297).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SourceFormat {
    Png,
    Jpeg,
    Webp,
}

impl SourceFormat {
    /// The format of the file, recognised by its first bytes; a GIF is
    /// refused.
    fn of(bytes: &[u8]) -> Result<Self, PhotoRefusal> {
        match sniff(bytes) {
            Some(ImageFormat::Png) => Ok(Self::Png),
            Some(ImageFormat::Jpeg) => Ok(Self::Jpeg),
            Some(ImageFormat::Webp) => Ok(Self::Webp),
            Some(ImageFormat::Gif) => Err(PhotoRefusal::Gif),
            None => Err(PhotoRefusal::NotAnImage),
        }
    }

    fn codec(self) -> image::ImageFormat {
        match self {
            Self::Png => image::ImageFormat::Png,
            Self::Jpeg => image::ImageFormat::Jpeg,
            Self::Webp => image::ImageFormat::WebP,
        }
    }
}

/// Decodes the image and reads its orientation (an unreadable one counts
/// as none); the size is checked on the header before the pixels are
/// allocated. An animated WebP gives its first frame (P7).
fn decode(bytes: &[u8], format: SourceFormat) -> Result<(DynamicImage, Orientation), PhotoRefusal> {
    let refused = |error: ImageError| match error {
        ImageError::Limits(_) => PhotoRefusal::TooManyPixels,
        ImageError::Decoding(_)
        | ImageError::Encoding(_)
        | ImageError::Parameter(_)
        | ImageError::Unsupported(_)
        | ImageError::IoError(_) => PhotoRefusal::NotAnImage,
    };
    let mut decoder = ImageReader::with_format(Cursor::new(bytes), format.codec())
        .into_decoder()
        .map_err(refused)?;
    if !fits_in_memory(decoder.total_bytes()) {
        return Err(PhotoRefusal::TooManyPixels);
    }
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let image = DynamicImage::from_decoder(decoder).map_err(refused)?;
    Ok((image, orientation))
}

/// The largest square around the centre of the image.
fn crop(image: DynamicImage) -> DynamicImage {
    let (width, height) = (image.width(), image.height());
    let side = width.min(height);
    if width == height {
        return image;
    }
    image.crop_imm((width - side) / 2, (height - side) / 2, side, side)
}

/// The square brought to 256 px if it is larger; never enlarged.
fn reduce(square: DynamicImage) -> DynamicImage {
    let limit = u32::try_from(MAX_AVATAR_PIXELS).unwrap_or(u32::MAX);
    if square.width() <= limit {
        square
    } else {
        square.thumbnail_exact(limit, limit)
    }
}

/// Encodes the square: PNG if it lets the background through, JPEG
/// otherwise; the quality, then the side, go down until it fits in
/// 256 KiB.
fn encode(square: &DynamicImage) -> Result<PreparedPhoto, PhotoRefusal> {
    let opaque = is_opaque(square);
    let mut side = square.width();
    while side > 0 {
        let image = if side == square.width() {
            square.clone()
        } else {
            square.thumbnail_exact(side, side)
        };
        if let Some(bytes) = within_limit(&image, opaque).map_err(|_| PhotoRefusal::Encoding)? {
            let format = if opaque {
                AvatarFormat::Jpeg
            } else {
                AvatarFormat::Png
            };
            let side = AvatarPixels::new(u64::from(side)).map_err(|_| PhotoRefusal::Encoding)?;
            return Ok(PreparedPhoto {
                bytes: bytes.into(),
                format,
                side,
            });
        }
        side = side.saturating_sub(SIDE_STEP);
    }
    Err(PhotoRefusal::Encoding)
}

/// The first encoding of `image` that fits in 256 KiB, if any: PNG for a
/// translucent image, JPEG at decreasing qualities for an opaque one.
fn within_limit(image: &DynamicImage, opaque: bool) -> Result<Option<Vec<u8>>, ImageError> {
    if !opaque {
        let bytes = png(image)?;
        return Ok(fits(&bytes).then_some(bytes));
    }
    for quality in JPEG_QUALITIES {
        let bytes = jpeg(image, quality)?;
        if fits(&bytes) {
            return Ok(Some(bytes));
        }
    }
    Ok(None)
}

fn fits(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.len() as u64 <= MAX_AVATAR_BYTES
}

fn jpeg(image: &DynamicImage, quality: u8) -> Result<Vec<u8>, ImageError> {
    let mut out = Vec::new();
    image
        .to_rgb8()
        .write_with_encoder(JpegEncoder::new_with_quality(&mut out, quality))?;
    Ok(out)
}

fn png(image: &DynamicImage) -> Result<Vec<u8>, ImageError> {
    let mut out = Vec::new();
    image
        .to_rgba8()
        .write_with_encoder(PngEncoder::new(&mut out))?;
    Ok(out)
}

#[cfg(test)]
#[path = "photo_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "photo_metadata_tests.rs"]
mod metadata_tests;

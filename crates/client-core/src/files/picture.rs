//! Preparation of an image before it is sent (F239): recognised by its
//! first bytes, not by its name; a PNG, JPEG or WebP is decoded, reduced
//! to 2,560 px on its longest side, turned upright according to its EXIF
//! orientation and encoded again, which leaves every metadata (EXIF, GPS
//! position, text, colour profile) behind; a GIF is sent as it is. Pure
//! functions on bytes; slow on a large image: call them outside an async
//! task.
//!
//! Only an image the decoder cannot read (truncated file, fake signature)
//! becomes a plain file. A readable image that cannot be prepared is
//! refused, never sent with its metadata: among others, one whose decoded
//! pixels would take more than 256 MiB, checked on the dimensions its
//! header announces, before anything is allocated.

use std::io::Cursor;

use disvoice_protocol::{ImageFormat, PixelSize, UploadContent};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageReader};

use super::encode::{Conversion, Still, encode};
use super::thumbnail::{Thumbnail, fit};

/// Longest side of an image sent, in pixels (F239).
pub(crate) const MAX_SIDE: u32 = 2_560;

/// Most memory the decoded pixels of an image may take: an 8,000 ×
/// 8,000 px image with transparency fits.
pub(crate) const MAX_DECODED_BYTES: u64 = 256 * 1024 * 1024;

/// What the first bytes of a file say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Signature {
    Still(Still),
    Gif,
}

/// A file once prepared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Prepared {
    /// Not an image, or an image the decoder cannot read: sent as it is,
    /// as a plain file.
    Plain,
    /// GIF: sent as it is, byte for byte, with the thumbnail of its first
    /// frame.
    Gif(Preview),
    /// PNG, JPEG or WebP encoded again: upright, without metadata, reduced.
    Rewritten {
        /// Bytes to send instead of the file's.
        bytes: Vec<u8>,
        /// Format, size and thumbnail.
        preview: Preview,
        /// Same format as the original, or turned into a JPEG.
        conversion: Conversion,
    },
}

/// Why a readable image is refused rather than sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum ImageRefusal {
    /// Its decoded pixels would exceed [`MAX_DECODED_BYTES`].
    #[error("decoded image above 256 MiB")]
    TooManyPixels,
    /// File too large to be read for its preparation.
    #[error("image file too large to be prepared")]
    TooHeavyToRead,
    /// The encoder failed.
    #[error("image could not be encoded again")]
    Encoding,
    /// No thumbnail fits in 256 KiB, or it could not be made.
    #[error("no thumbnail could be made")]
    Thumbnail,
    /// A side above what the protocol describes (32,767 px).
    #[error("image side above 32,767 px")]
    Dimensions,
}

/// What is announced of a prepared image, and its thumbnail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Preview {
    pub(crate) format: ImageFormat,
    pub(crate) width: PixelSize,
    pub(crate) height: PixelSize,
    pub(crate) thumbnail: Thumbnail,
}

impl Preview {
    fn of(image: &DynamicImage, format: ImageFormat) -> Result<Self, ImageRefusal> {
        let thumbnail = Thumbnail::of(image)
            .map_err(|_| ImageRefusal::Thumbnail)?
            .ok_or(ImageRefusal::Thumbnail)?;
        let pixels =
            |side: u32| PixelSize::new(u64::from(side)).map_err(|_| ImageRefusal::Dimensions);
        Ok(Self {
            format,
            width: pixels(image.width())?,
            height: pixels(image.height())?,
            thumbnail,
        })
    }

    /// Content announced by `begin_upload`.
    pub(crate) fn content(&self) -> UploadContent {
        UploadContent::Image {
            format: self.format,
            width: self.width,
            height: self.height,
            thumbnail_size: self.thumbnail.size(),
        }
    }
}

/// Image format given by the first bytes of a file, whatever its name.
pub(crate) fn sniff(head: &[u8]) -> Option<ImageFormat> {
    signature(head).map(|signature| match signature {
        Signature::Still(still) => protocol_format(still),
        Signature::Gif => ImageFormat::Gif,
    })
}

fn signature(head: &[u8]) -> Option<Signature> {
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(Signature::Still(Still::Png))
    } else if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(Signature::Still(Still::Jpeg))
    } else if head.len() >= 12 && head.starts_with(b"RIFF") && &head[8..12] == b"WEBP" {
        Some(Signature::Still(Still::Webp))
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        Some(Signature::Gif)
    } else {
        None
    }
}

/// Prepares a file; `max` is the server's limit, in bytes. The decoded
/// image is dropped before returning: only encoded bytes stay.
pub(crate) fn prepare(bytes: &[u8], max: u64) -> Result<Prepared, ImageRefusal> {
    match signature(bytes) {
        None => Ok(Prepared::Plain),
        Some(Signature::Gif) => match decode(bytes, image::ImageFormat::Gif)? {
            // First frame only: the animation is never decoded here.
            Some((first, _)) => Ok(Prepared::Gif(Preview::of(&first, ImageFormat::Gif)?)),
            None => Ok(Prepared::Plain),
        },
        Some(Signature::Still(still)) => match decode(bytes, codec(still))? {
            Some(decoded) => rewrite(decoded, still, (bytes.len() as u64, max)),
            None => Ok(Prepared::Plain),
        },
    }
}

fn rewrite(
    (decoded, orientation): (DynamicImage, Orientation),
    still: Still,
    sizes: (u64, u64),
) -> Result<Prepared, ImageRefusal> {
    // Reduced before being turned: the longest side does not change, and
    // the turn then copies the small image, not the large one.
    let mut image = reduce(decoded);
    image.apply_orientation(orientation);
    let encoded = encode(&image, still, sizes).map_err(|_| ImageRefusal::Encoding)?;
    let format = match encoded.conversion {
        Conversion::Kept => protocol_format(still),
        Conversion::ToJpeg => ImageFormat::Jpeg,
    };
    Ok(Prepared::Rewritten {
        preview: Preview::of(&image, format)?,
        bytes: encoded.bytes,
        conversion: encoded.conversion,
    })
}

/// Decodes the image and reads its EXIF orientation (an unreadable one
/// counts as none). `None`: the decoder cannot read it. The size is
/// checked on the header before the pixels are allocated.
fn decode(
    bytes: &[u8],
    format: image::ImageFormat,
) -> Result<Option<(DynamicImage, Orientation)>, ImageRefusal> {
    let unreadable = |error: ImageError| match error {
        ImageError::Limits(_) => Err(ImageRefusal::TooManyPixels),
        ImageError::Decoding(_)
        | ImageError::Encoding(_)
        | ImageError::Parameter(_)
        | ImageError::Unsupported(_)
        | ImageError::IoError(_) => {
            tracing::info!("image sent as a plain file: {error}");
            Ok(None)
        }
    };
    let mut decoder = match ImageReader::with_format(Cursor::new(bytes), format).into_decoder() {
        Ok(decoder) => decoder,
        Err(error) => return unreadable(error),
    };
    if !fits_in_memory(decoder.total_bytes()) {
        return Err(ImageRefusal::TooManyPixels);
    }
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    match DynamicImage::from_decoder(decoder) {
        Ok(image) => Ok(Some((image, orientation))),
        Err(error) => unreadable(error),
    }
}

/// May the decoded pixels, of this many bytes, be held in memory?
pub(crate) fn fits_in_memory(decoded_bytes: u64) -> bool {
    decoded_bytes <= MAX_DECODED_BYTES
}

/// The image brought to 2,560 px on its longest side if it is larger; the
/// large one is dropped here.
fn reduce(image: DynamicImage) -> DynamicImage {
    let (width, height) = fit(image.width(), image.height(), MAX_SIDE);
    if (width, height) == (image.width(), image.height()) {
        image
    } else {
        image.thumbnail_exact(width, height)
    }
}

fn codec(still: Still) -> image::ImageFormat {
    match still {
        Still::Png => image::ImageFormat::Png,
        Still::Jpeg => image::ImageFormat::Jpeg,
        Still::Webp => image::ImageFormat::WebP,
    }
}

fn protocol_format(still: Still) -> ImageFormat {
    match still {
        Still::Png => ImageFormat::Png,
        Still::Jpeg => ImageFormat::Jpeg,
        Still::Webp => ImageFormat::Webp,
    }
}

#[cfg(test)]
#[path = "picture_tests.rs"]
pub(crate) mod tests;

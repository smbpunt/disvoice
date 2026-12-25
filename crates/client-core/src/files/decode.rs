//! Decoding of an image whose file is not trusted: its size is read on its
//! header, before the pixels are allocated.

use std::io::Cursor;

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader, Limits};

use super::picture::{MAX_DECODED_BYTES, fits_in_memory};

/// Why an image is not decoded.
#[derive(Debug, thiserror::Error)]
pub(crate) enum DecodeRefusal {
    /// Its pixels would take more than what the client holds in memory, or
    /// more than what the caller accepts.
    #[error("too many pixels")]
    TooManyPixels,
    /// The decoder cannot read it.
    #[error(transparent)]
    Unreadable(ImageError),
}

impl DecodeRefusal {
    fn of(error: ImageError) -> Self {
        match error {
            ImageError::Limits(_) => Self::TooManyPixels,
            ImageError::Decoding(_)
            | ImageError::Encoding(_)
            | ImageError::Parameter(_)
            | ImageError::Unsupported(_)
            | ImageError::IoError(_) => Self::Unreadable(error),
        }
    }
}

/// Decodes the image and reads its EXIF orientation (an unreadable one
/// counts as none). `accepts` judges the width and the height its header
/// announces, before anything is allocated for them. Only the first frame
/// of an animation is decoded.
pub(crate) fn decode(
    bytes: &[u8],
    format: ImageFormat,
    accepts: impl FnOnce(u32, u32) -> bool,
) -> Result<(DynamicImage, Orientation), DecodeRefusal> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    // The decoder of a GIF counts several canvases: the default suits it.
    if format != ImageFormat::Gif {
        let mut limits = Limits::default();
        limits.max_alloc = Some(MAX_DECODED_BYTES);
        reader.limits(limits);
    }
    let mut decoder = reader.into_decoder().map_err(DecodeRefusal::of)?;
    let (width, height) = decoder.dimensions();
    if !accepts(width, height) || !fits_in_memory(decoder.total_bytes()) {
        return Err(DecodeRefusal::TooManyPixels);
    }
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let image = DynamicImage::from_decoder(decoder).map_err(DecodeRefusal::of)?;
    Ok((image, orientation))
}

//! What the server checks of a theme it receives, never believing the client
//! of the admin (F507); pure logic. The values go through `disvoice-theme`,
//! the code every client runs; the image, through its header alone: its
//! format and its sides are those announced. No pixel is decoded, so an image
//! cut short gets through, and the members see the theme without it.

use std::io::Cursor;

use disvoice_protocol::{
    BackgroundDimensions, BackgroundFormat, ErrorCode, MAX_THEME_BACKGROUND_BYTES, ThemeValues,
    UploadId,
};
use disvoice_theme::Theme;
use image::{ImageDecoder, ImageFormat, ImageReader, Limits};

use crate::files::{BlobHash, Signature};

/// Most bytes the reading of a header may allocate: 32 MiB, those of the
/// largest background image at the deepest colour.
const MAX_HEADER_ALLOC: u64 = 32 * MAX_THEME_BACKGROUND_BYTES;

/// The values are not a theme, or do not go with the image given (F507).
/// Which problem it is stays here: the admin reads them all before sending.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid theme")]
pub(crate) struct InvalidTheme;

impl From<InvalidTheme> for ErrorCode {
    fn from(_: InvalidTheme) -> Self {
        ErrorCode::InvalidTheme
    }
}

/// Is there an image next to the values?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Image {
    /// An upload is given for it.
    Given,
    /// None is.
    Absent,
}

/// Values accepted by `disvoice-theme`, that name an image if and only if one
/// is given with them. Only [`check_values`] builds them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CheckedValues(ThemeValues);

impl CheckedValues {
    /// The file of the theme, as its author wrote it.
    pub(crate) fn text(&self) -> &ThemeValues {
        &self.0
    }
}

/// Checks the values of a theme sent with or without an image.
pub(crate) fn check_values(
    values: ThemeValues,
    image: Image,
) -> Result<CheckedValues, InvalidTheme> {
    let theme = Theme::parse(values.as_str().as_bytes()).map_err(|_| InvalidTheme)?;
    match (theme.backdrop.image, image) {
        (Some(_), Image::Given) | (None, Image::Absent) => Ok(CheckedValues(values)),
        (Some(_), Image::Absent) | (None, Image::Given) => Err(InvalidTheme),
    }
}

/// An upload whose file was read, and is the image it was announced to be.
/// Only [`check_image`] builds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CheckedImage {
    /// The upload.
    pub(crate) upload: UploadId,
    /// The content that was read.
    pub(crate) content: BlobHash,
}

/// Image announced by an upload, whose content is received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AnnouncedImage {
    /// The upload.
    pub(crate) upload: UploadId,
    /// Content received.
    pub(crate) content: BlobHash,
    /// Announced format.
    pub(crate) format: BackgroundFormat,
    /// Announced sides.
    pub(crate) dimensions: BackgroundDimensions,
}

/// The upload if `bytes`, its content, start like an image of the announced
/// format whose header gives the announced sides; `None` otherwise. Blocking:
/// to be run off the Tokio tasks.
pub(crate) fn check_image(announced: AnnouncedImage, bytes: &[u8]) -> Option<CheckedImage> {
    let (signature, format) = match announced.format {
        BackgroundFormat::Png => (Signature::Png, ImageFormat::Png),
        BackgroundFormat::Jpeg => (Signature::Jpeg, ImageFormat::Jpeg),
    };
    if Signature::of(bytes) != signature {
        return None;
    }
    let (width, height) = sides(bytes, format)?;
    let expected = announced.dimensions;
    let same =
        u64::from(width) == expected.width().get() && u64::from(height) == expected.height().get();
    same.then_some(CheckedImage {
        upload: announced.upload,
        content: announced.content,
    })
}

/// Width and height the header of an image gives; `None` if it cannot be
/// read.
fn sides(bytes: &[u8], format: ImageFormat) -> Option<(u32, u32)> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_HEADER_ALLOC);
    reader.limits(limits);
    Some(reader.into_decoder().ok()?.dimensions())
}

#[cfg(test)]
mod tests;

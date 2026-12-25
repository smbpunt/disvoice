//! The background image of a server's theme, never believed (F507): its
//! weight, its format and its sides are those announced, read on its header
//! before any pixel is decoded, then under the bounds of a prepared image.

use disvoice_protocol::{BackgroundFormat, ImageFormat, ThemeBackground};

use crate::app::backdrop::BackdropPicture;
use crate::files::display::DisplayError;
use crate::files::picture::sniff;

/// Last bytes of a JPEG. The decoder says nothing of a missing end: it paints
/// the rest in grey.
const JPEG_END: [u8; 2] = [0xFF, 0xD9];

/// Why an image is refused: its theme applies without it.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ImageFault {
    /// More or fewer bytes than announced.
    #[error("not the announced weight")]
    Weight,
    /// Not the first bytes of the announced format.
    #[error("not the announced format")]
    Format,
    /// A JPEG without its end.
    #[error("cut short")]
    CutShort,
    /// The header gives other sides.
    #[error("not the announced sides")]
    Sides,
    /// Too large, damaged or cut short.
    #[error(transparent)]
    Unreadable(#[from] DisplayError),
}

/// Checks `picture` without decoding a pixel.
pub(super) fn check_file(
    picture: &BackdropPicture,
    announced: &ThemeBackground,
) -> Result<(), ImageFault> {
    let bytes = picture.bytes();
    if bytes.len() as u64 != announced.size.get() {
        return Err(ImageFault::Weight);
    }
    if sniff(bytes) != Some(ImageFormat::from(announced.format)) {
        return Err(ImageFault::Format);
    }
    match announced.format {
        BackgroundFormat::Jpeg if !bytes.ends_with(&JPEG_END) => return Err(ImageFault::CutShort),
        BackgroundFormat::Jpeg | BackgroundFormat::Png => {}
    }
    let (width, height) = picture.sides()?;
    let (sides, expected) = ((u64::from(width), u64::from(height)), announced.dimensions);
    if sides != (expected.width().get(), expected.height().get()) {
        return Err(ImageFault::Sides);
    }
    Ok(())
}

/// Checks an image received, decoded once to be sure that it is whole.
/// Blocking: outside the Tokio tasks.
pub(crate) fn check(
    picture: &BackdropPicture,
    announced: &ThemeBackground,
) -> Result<(), ImageFault> {
    check_file(picture, announced)?;
    picture.decode()?;
    Ok(())
}

//! Rules of the GIF library that are not rights (F251, F252): a disabled
//! library refuses what would read it or bring something into it, and only
//! a GIF is imported.

use disvoice_protocol::{ErrorCode, GifLibraryState, ImageFormat, UploadContent};

use crate::rights::{self, Denied, Powers};

/// Request refused by the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum LibraryRefusal {
    /// One may not manage the library (`forbidden`).
    #[error(transparent)]
    Denied(#[from] Denied),
    /// The library is disabled (F252).
    #[error("GIF library disabled")]
    Disabled,
    /// The file is not a GIF (F251).
    #[error("not a GIF")]
    NotAGif,
}

impl From<LibraryRefusal> for ErrorCode {
    fn from(refusal: LibraryRefusal) -> Self {
        match refusal {
            LibraryRefusal::Denied(denied) => denied.into(),
            LibraryRefusal::Disabled => ErrorCode::GifLibraryDisabled,
            LibraryRefusal::NotAGif => ErrorCode::NotAGif,
        }
    }
}

/// The library must be enabled to list, send or import a GIF (F252).
pub(crate) fn require_enabled(state: GifLibraryState) -> Result<(), LibraryRefusal> {
    match state {
        GifLibraryState::Enabled => Ok(()),
        GifLibraryState::Disabled => Err(LibraryRefusal::Disabled),
    }
}

/// Is this announced file a GIF image? Its dimensions and its thumbnail are
/// what the library shows of it.
pub(crate) fn announced_gif(content: &UploadContent) -> bool {
    match content {
        UploadContent::Image { format, .. } => *format == ImageFormat::Gif,
        UploadContent::File | UploadContent::Avatar { .. } | UploadContent::Background { .. } => {
            false
        }
    }
}

/// `begin_upload` for the library (F251), in this order: the right
/// (`forbidden`), the library enabled (`gif_library_disabled`), an image of
/// format GIF (`not_a_gif`).
pub(crate) fn admit_import(
    powers: Powers,
    state: GifLibraryState,
    content: &UploadContent,
) -> Result<(), LibraryRefusal> {
    rights::authorize_gifs(powers)?;
    require_enabled(state)?;
    if announced_gif(content) {
        Ok(())
    } else {
        Err(LibraryRefusal::NotAGif)
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{PixelSize, ThumbnailSize};

    use super::*;

    fn image(format: ImageFormat) -> UploadContent {
        UploadContent::Image {
            format,
            width: PixelSize::new(4).unwrap(),
            height: PixelSize::new(4).unwrap(),
            thumbnail_size: ThumbnailSize::new(2).unwrap(),
        }
    }

    #[test]
    fn an_import_is_checked_right_first_then_state_then_format() {
        let gif = image(ImageFormat::Gif);
        let (enabled, disabled) = (GifLibraryState::Enabled, GifLibraryState::Disabled);
        assert_eq!(admit_import(Powers::admin(), enabled, &gif), Ok(()));
        let member = admit_import(Powers::member(), disabled, &UploadContent::File);
        assert_eq!(member.map_err(ErrorCode::from), Err(ErrorCode::Forbidden));
        let off = admit_import(Powers::admin(), disabled, &UploadContent::File);
        assert_eq!(off, Err(LibraryRefusal::Disabled));
        for content in [UploadContent::File, image(ImageFormat::Png)] {
            let refused = admit_import(Powers::admin(), enabled, &content);
            assert_eq!(refused.map_err(ErrorCode::from), Err(ErrorCode::NotAGif));
        }
    }
}

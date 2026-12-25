//! Pictures shown by the client (F240 to F242, F244), as logic the
//! interface only wraps: a still image decoded for the screen, a GIF
//! decoded one frame at a time, the box a thumbnail reserves in the
//! thread, and the rule of what a picture cache keeps (retained by the
//! T75 prototype: only what the last draw asked for).
//!
//! Nothing here touches the screen: the interface turns a decoded frame
//! into its own image type and releases it.

mod gif;
mod layout;
mod photo;
mod playback;
mod retention;
mod still;

pub use gif::{GifFrames, GifStream, frame_delay};
pub use layout::{THUMBNAIL_BOX, card_thumbnail_box, fitted, thumbnail_box};
pub(crate) use photo::photo_fits;
pub use photo::{decode_photo, photo_side};
pub use playback::{Offered, Playback};
pub use retention::Retention;
pub use still::{PictureUse, decode_still};
#[cfg(feature = "share")]
pub(crate) use still::{StillBounds, decode_within, sides_within};

/// Why a picture cannot be shown.
#[derive(Debug, thiserror::Error)]
pub enum DisplayError {
    /// Not a PNG, JPEG, WebP or GIF, or damaged.
    #[error("unreadable picture: {0}")]
    Unreadable(String),
    /// More pixels than the screen use allows.
    #[error("picture too large to be shown")]
    TooLarge,
}

impl DisplayError {
    fn of(error: image::ImageError) -> Self {
        match error {
            image::ImageError::Limits(_) => Self::TooLarge,
            image::ImageError::Decoding(_)
            | image::ImageError::Encoding(_)
            | image::ImageError::Parameter(_)
            | image::ImageError::Unsupported(_)
            | image::ImageError::IoError(_) => Self::Unreadable(error.to_string()),
        }
    }
}

/// Swaps red and blue: the frames go to the screen in BGRA order, the
/// order GPUI's images expect.
fn to_bgra(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
}

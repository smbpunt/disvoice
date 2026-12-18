//! Profile pictures (F297 to F303): identifier, size and the shape of the
//! image announced by `begin_upload`.

use crate::constants::{MAX_AVATAR_BYTES, MAX_AVATAR_ID_CHARS, MAX_AVATAR_PIXELS};
use crate::error::ValidationError;
use crate::types::bounded::{BoundedInt, RangeRule};
use crate::types::files::ImageFormat;
use crate::types::text::{Alphabet, BoundedText, Edges, Lines, TextRule};

/// Rule for profile picture identifiers: 1 to 128 characters among
/// `A-Z a-z 0-9 _ -`.
#[derive(Debug)]
pub enum AvatarIdRule {}
impl TextRule for AvatarIdRule {
    const FIELD: &'static str = "avatar";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_AVATAR_ID_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
    const ALPHABET: Alphabet = Alphabet::Opaque;
}

/// Opaque identifier of a profile picture: it changes with every new
/// picture and is never a `FileId`. The client uses it as a cache key and
/// infers nothing from it.
pub type AvatarId = BoundedText<AvatarIdRule>;

/// Rule for profile picture sizes: 1 byte to 256 KiB (F298).
#[derive(Debug)]
pub enum AvatarSizeRule {}
impl RangeRule for AvatarSizeRule {
    const FIELD: &'static str = "max_bytes";
    const MIN: u64 = 1;
    const MAX: u64 = MAX_AVATAR_BYTES;
}

/// Size of a profile picture, in bytes.
pub type AvatarSize = BoundedInt<AvatarSizeRule>;

/// Rule for the side of a profile picture: 1 to 256 pixels (F298).
#[derive(Debug)]
pub enum AvatarPixelsRule {}
impl RangeRule for AvatarPixelsRule {
    const FIELD: &'static str = "pixels";
    const MIN: u64 = 1;
    const MAX: u64 = MAX_AVATAR_PIXELS;
}

/// Side of a profile picture, in pixels: the picture is square.
pub type AvatarPixels = BoundedInt<AvatarPixelsRule>;

/// Format of a profile picture: an image format other than GIF (F297).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AvatarFormat {
    /// PNG.
    Png,
    /// JPEG.
    Jpeg,
    /// WebP.
    Webp,
}

impl From<AvatarFormat> for ImageFormat {
    fn from(format: AvatarFormat) -> Self {
        match format {
            AvatarFormat::Png => ImageFormat::Png,
            AvatarFormat::Jpeg => ImageFormat::Jpeg,
            AvatarFormat::Webp => ImageFormat::Webp,
        }
    }
}

impl TryFrom<ImageFormat> for AvatarFormat {
    type Error = ValidationError;
    fn try_from(format: ImageFormat) -> Result<Self, Self::Error> {
        match format {
            ImageFormat::Png => Ok(AvatarFormat::Png),
            ImageFormat::Jpeg => Ok(AvatarFormat::Jpeg),
            ImageFormat::Webp => Ok(AvatarFormat::Webp),
            ImageFormat::Gif => Err(ValidationError::Inconsistent { field: "format" }),
        }
    }
}

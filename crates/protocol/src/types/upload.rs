//! Uploads: what the client asks to send before sending the bytes over
//! HTTP (F233 to F239, F298), and lists of attached identifiers.

use serde::{Deserialize, Serialize};

use crate::constants::{
    MAX_ATTACHMENTS, MAX_AVATAR_PIXELS, MAX_PIXEL_SIZE, MAX_THEME_BACKGROUND_PIXELS,
};
use crate::error::ValidationError;
use crate::types::avatar::{AvatarFormat, AvatarPixels, AvatarPixelsRule};
use crate::types::bounded::RangeRule;
use crate::types::files::{
    FileKind, FileName, FileSize, ImageFormat, PixelSize, PixelSizeRule, ThumbnailSize,
};
use crate::types::ids::{ChannelId, FileMarker, Id, UploadMarker};
use crate::types::theme::{BackgroundDimensions, BackgroundFormat, BackgroundPixelsRule};

/// What an upload will become. In JSON: `{"kind":"channel","channel_id":2}`,
/// `{"kind":"gif_library"}`, `{"kind":"avatar"}`,
/// `{"kind":"server_photo"}` or `{"kind":"theme_background"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UploadTarget {
    /// Attachment of a future message of this channel or conversation.
    Channel {
        /// Channel of the message.
        channel_id: ChannelId,
    },
    /// Import into the GIF library by an admin (F251).
    GifLibrary,
    /// Profile picture of the uploader (F298).
    Avatar,
    /// Picture of the server, by an admin (F361): same rules as `avatar`.
    ServerPhoto,
    /// Background image of the theme of the server, by an admin (F506).
    ThemeBackground,
}

/// Content of an upload: an image always comes with its thumbnail, another
/// file never; a profile picture is a square image without thumbnail, a
/// background image has no thumbnail either.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UploadContent {
    /// Any file.
    File,
    /// Image, prepared by the client (F239).
    Image {
        /// Format.
        format: ImageFormat,
        /// Width.
        width: PixelSize,
        /// Height.
        height: PixelSize,
        /// Size of the thumbnail, sent after the file.
        thumbnail_size: ThumbnailSize,
    },
    /// Profile picture, prepared by the client (F298); only for the targets
    /// `avatar` and `server_photo`.
    Avatar {
        /// Format, never GIF.
        format: AvatarFormat,
        /// Width and height.
        side: AvatarPixels,
    },
    /// Background image, prepared by the client (F502); only for the target
    /// `theme_background`.
    Background {
        /// Format, PNG or JPEG.
        format: BackgroundFormat,
        /// Width and height.
        dimensions: BackgroundDimensions,
    },
}

// A profile picture and a background image always have a valid image size:
// both bounds are checked, `UploadContent::kind` relies on them.
const _: () = assert!(
    <PixelSizeRule as RangeRule>::MIN <= <AvatarPixelsRule as RangeRule>::MIN
        && MAX_AVATAR_PIXELS <= MAX_PIXEL_SIZE
        && <PixelSizeRule as RangeRule>::MIN <= <BackgroundPixelsRule as RangeRule>::MIN
        && MAX_THEME_BACKGROUND_PIXELS <= MAX_PIXEL_SIZE
);

impl UploadContent {
    /// Kind of the file the upload will become.
    pub fn kind(self) -> FileKind {
        match self {
            UploadContent::File => FileKind::File,
            UploadContent::Image {
                format,
                width,
                height,
                ..
            } => FileKind::Image {
                format,
                width,
                height,
            },
            UploadContent::Avatar { format, side } => {
                // Cannot fail: checked by the assertion above.
                let side = PixelSize::constant(side.get());
                FileKind::Image {
                    format: format.into(),
                    width: side,
                    height: side,
                }
            }
            // Cannot fail: same assertion.
            UploadContent::Background { format, dimensions } => FileKind::Image {
                format: format.into(),
                width: PixelSize::constant(dimensions.width().get()),
                height: PixelSize::constant(dimensions.height().get()),
            },
        }
    }

    /// Size of the thumbnail, for an image of a message or of the library.
    pub fn thumbnail_size(self) -> Option<ThumbnailSize> {
        match self {
            UploadContent::File
            | UploadContent::Avatar { .. }
            | UploadContent::Background { .. } => None,
            UploadContent::Image { thumbnail_size, .. } => Some(thumbnail_size),
        }
    }
}

/// File announced by `begin_upload`.
///
/// In JSON: `{"name":"a.png","size":1234,"kind":{…},"thumbnail_size":512}`,
/// `thumbnail_size` being given if and only if `kind` is an image and the
/// target is `channel` or `gif_library`. For `avatar` and `server_photo`,
/// `kind` is a square PNG, JPEG or WebP image of at most 256 pixels; for
/// `theme_background`, a PNG or JPEG image of at most 2,560 pixels a side and
/// 3,686,400 pixels in all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadSpec {
    /// Name of the file; ignored for a profile picture and a background
    /// image.
    pub name: FileName,
    /// Size of the file.
    pub size: FileSize,
    /// Image with its thumbnail, profile picture, background image or other
    /// file.
    pub content: UploadContent,
}

/// `UploadSpec` as written in JSON: its form depends on the target.
#[derive(Serialize, Deserialize)]
pub(crate) struct RawUploadSpec {
    name: FileName,
    size: FileSize,
    kind: FileKind,
    thumbnail_size: Option<ThumbnailSize>,
}

impl UploadSpec {
    /// Validates the JSON form of a file announced for this target.
    pub(crate) fn from_raw(
        target: UploadTarget,
        raw: RawUploadSpec,
    ) -> Result<Self, ValidationError> {
        let content = match target {
            UploadTarget::Channel { .. } | UploadTarget::GifLibrary => {
                file_content(raw.kind, raw.thumbnail_size)?
            }
            UploadTarget::Avatar | UploadTarget::ServerPhoto => {
                avatar_content(raw.kind, raw.thumbnail_size)?
            }
            UploadTarget::ThemeBackground => background_content(raw.kind, raw.thumbnail_size)?,
        };
        Ok(Self {
            name: raw.name,
            size: raw.size,
            content,
        })
    }
}

/// An image with its thumbnail, or another file without one.
fn file_content(
    kind: FileKind,
    thumbnail_size: Option<ThumbnailSize>,
) -> Result<UploadContent, ValidationError> {
    match (kind, thumbnail_size) {
        (FileKind::File, None) => Ok(UploadContent::File),
        (
            FileKind::Image {
                format,
                width,
                height,
            },
            Some(thumbnail_size),
        ) => Ok(UploadContent::Image {
            format,
            width,
            height,
            thumbnail_size,
        }),
        (FileKind::File, Some(_)) | (FileKind::Image { .. }, None) => {
            Err(ValidationError::Inconsistent {
                field: "thumbnail_size",
            })
        }
    }
}

/// A square PNG, JPEG or WebP image of at most 256 pixels, without
/// thumbnail.
fn avatar_content(
    kind: FileKind,
    thumbnail_size: Option<ThumbnailSize>,
) -> Result<UploadContent, ValidationError> {
    let (format, width, height) = bare_image(kind, thumbnail_size)?;
    if width != height {
        return Err(ValidationError::Inconsistent { field: "height" });
    }
    Ok(UploadContent::Avatar {
        format: AvatarFormat::try_from(format)?,
        side: AvatarPixels::new(width.get())?,
    })
}

/// A PNG or JPEG image within the bounds of its sides and of its surface,
/// without thumbnail.
fn background_content(
    kind: FileKind,
    thumbnail_size: Option<ThumbnailSize>,
) -> Result<UploadContent, ValidationError> {
    let (format, width, height) = bare_image(kind, thumbnail_size)?;
    Ok(UploadContent::Background {
        format: BackgroundFormat::try_from(format)?,
        dimensions: BackgroundDimensions::new(width.get(), height.get())?,
    })
}

/// Format, width and height of an image announced without thumbnail.
fn bare_image(
    kind: FileKind,
    thumbnail_size: Option<ThumbnailSize>,
) -> Result<(ImageFormat, PixelSize, PixelSize), ValidationError> {
    match (kind, thumbnail_size) {
        (
            FileKind::Image {
                format,
                width,
                height,
            },
            None,
        ) => Ok((format, width, height)),
        (FileKind::Image { .. }, Some(_)) => Err(ValidationError::Inconsistent {
            field: "thumbnail_size",
        }),
        (FileKind::File, _) => Err(ValidationError::Inconsistent { field: "kind" }),
    }
}

impl From<UploadSpec> for RawUploadSpec {
    fn from(spec: UploadSpec) -> Self {
        Self {
            name: spec.name,
            size: spec.size,
            kind: spec.content.kind(),
            thumbnail_size: spec.content.thumbnail_size(),
        }
    }
}

/// Identifiers attached to a message: 0 to `MAX_ATTACHMENTS`, without
/// duplicates, in the order given. In JSON: a list of integers.
#[derive(Serialize, Deserialize)]
#[serde(
    try_from = "Vec<Id<M>>",
    into = "Vec<Id<M>>",
    bound(serialize = "", deserialize = "")
)]
pub struct AttachmentIds<M>(Vec<Id<M>>);

/// Uploads attached by `send_message`, in the order of the message.
pub type UploadIds = AttachmentIds<UploadMarker>;
/// Files removed by `edit_message` (F238).
pub type FileIds = AttachmentIds<FileMarker>;

impl<M> AttachmentIds<M> {
    /// Validates and builds the list.
    pub fn new(ids: Vec<Id<M>>) -> Result<Self, ValidationError> {
        if ids.len() > MAX_ATTACHMENTS {
            return Err(ValidationError::OutOfRange {
                field: "attachments",
                min: 0,
                max: MAX_ATTACHMENTS as u64,
                actual: ids.len() as u64,
            });
        }
        let mut sorted = ids.clone();
        sorted.sort();
        sorted.dedup();
        if sorted.len() != ids.len() {
            return Err(ValidationError::Duplicate {
                field: "attachments",
            });
        }
        Ok(Self(ids))
    }

    /// Identifiers, in the order given.
    pub fn as_slice(&self) -> &[Id<M>] {
        &self.0
    }

    /// Is the list empty?
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<M> Default for AttachmentIds<M> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<M> Clone for AttachmentIds<M> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<M> PartialEq for AttachmentIds<M> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<M> Eq for AttachmentIds<M> {}

impl<M> std::fmt::Debug for AttachmentIds<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(&self.0).finish()
    }
}

impl<M> TryFrom<Vec<Id<M>>> for AttachmentIds<M> {
    type Error = ValidationError;
    fn try_from(ids: Vec<Id<M>>) -> Result<Self, Self::Error> {
        Self::new(ids)
    }
}

impl<M> From<AttachmentIds<M>> for Vec<Id<M>> {
    fn from(ids: AttachmentIds<M>) -> Self {
        ids.0
    }
}

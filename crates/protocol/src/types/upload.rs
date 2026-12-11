//! Uploads: what the client asks to send before sending the bytes over
//! HTTP (F233 to F239), and lists of attached identifiers.

use serde::{Deserialize, Serialize};

use crate::constants::MAX_ATTACHMENTS;
use crate::error::ValidationError;
use crate::types::files::{FileKind, FileName, FileSize, ImageFormat, PixelSize, ThumbnailSize};
use crate::types::ids::{ChannelId, FileMarker, Id, UploadMarker};

/// What an upload will become. In JSON: `{"kind":"channel","channel_id":2}`
/// or `{"kind":"gif_library"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UploadTarget {
    /// Attachment of a future message of this channel.
    Channel {
        /// Channel of the message.
        channel_id: ChannelId,
    },
    /// Import into the GIF library by an admin (F251).
    GifLibrary,
}

/// Content of an upload: an image always comes with its thumbnail, another
/// file never.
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
}

impl UploadContent {
    /// Kind of the attachment the upload will become.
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
        }
    }

    /// Size of the thumbnail, for an image.
    pub fn thumbnail_size(self) -> Option<ThumbnailSize> {
        match self {
            UploadContent::File => None,
            UploadContent::Image { thumbnail_size, .. } => Some(thumbnail_size),
        }
    }
}

/// File announced by `begin_upload`.
///
/// In JSON: `{"name":"a.png","size":1234,"kind":{…},"thumbnail_size":512}`,
/// `thumbnail_size` being given if and only if `kind` is an image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawUploadSpec", into = "RawUploadSpec")]
pub struct UploadSpec {
    /// Name of the file.
    pub name: FileName,
    /// Size of the file.
    pub size: FileSize,
    /// Image with its thumbnail, or other file.
    pub content: UploadContent,
}

#[derive(Serialize, Deserialize)]
struct RawUploadSpec {
    name: FileName,
    size: FileSize,
    kind: FileKind,
    thumbnail_size: Option<ThumbnailSize>,
}

impl TryFrom<RawUploadSpec> for UploadSpec {
    type Error = ValidationError;
    fn try_from(raw: RawUploadSpec) -> Result<Self, Self::Error> {
        let content = match (raw.kind, raw.thumbnail_size) {
            (FileKind::File, None) => UploadContent::File,
            (
                FileKind::Image {
                    format,
                    width,
                    height,
                },
                Some(thumbnail_size),
            ) => UploadContent::Image {
                format,
                width,
                height,
                thumbnail_size,
            },
            (FileKind::File, Some(_)) | (FileKind::Image { .. }, None) => {
                return Err(ValidationError::Inconsistent {
                    field: "thumbnail_size",
                });
            }
        };
        Ok(Self {
            name: raw.name,
            size: raw.size,
            content,
        })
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

//! Fields of the upload, storage and cleanup messages (F233, F255 to
//! F258, F298).

use serde::{Deserialize, Serialize};

use crate::error::ValidationError;
use crate::types::config::DeletionPolicy;
use crate::types::direct_members::DirectStorage;
use crate::types::storage::{
    ChannelStorage, CleanupAction, CleanupCount, CleanupTarget, QuotaSource, StorageLimits,
    StoredFile,
};
use crate::types::upload::{RawUploadSpec, UploadContent, UploadSpec, UploadTarget};
use crate::types::values::RequestId;

/// `begin_upload`: asks to send a file; answer `upload_ready`. A profile
/// picture is announced for the targets `avatar` and `server_photo`, a
/// background image for the target `theme_background`, and only for them.
///
/// In JSON: `{"target":{…},"file":{…}}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawBeginUpload", into = "RawBeginUpload")]
pub struct BeginUpload {
    target: UploadTarget,
    file: UploadSpec,
}

#[derive(Serialize, Deserialize)]
struct RawBeginUpload {
    target: UploadTarget,
    file: RawUploadSpec,
}

impl BeginUpload {
    /// Validates and builds the request: the target is `avatar` or
    /// `server_photo` if and only if the file is a profile picture, and
    /// `theme_background` if and only if it is a background image.
    pub fn new(target: UploadTarget, file: UploadSpec) -> Result<Self, ValidationError> {
        let expected = match file.content {
            UploadContent::File | UploadContent::Image { .. } => {
                matches!(
                    target,
                    UploadTarget::Channel { .. } | UploadTarget::GifLibrary
                )
            }
            UploadContent::Avatar { .. } => {
                matches!(target, UploadTarget::Avatar | UploadTarget::ServerPhoto)
            }
            UploadContent::Background { .. } => matches!(target, UploadTarget::ThemeBackground),
        };
        if expected {
            Ok(Self { target, file })
        } else {
            Err(ValidationError::Inconsistent { field: "target" })
        }
    }

    /// What the upload will become.
    pub fn target(&self) -> UploadTarget {
        self.target
    }

    /// Announced file.
    pub fn file(&self) -> &UploadSpec {
        &self.file
    }

    /// Target and file.
    pub fn into_parts(self) -> (UploadTarget, UploadSpec) {
        (self.target, self.file)
    }
}

impl TryFrom<RawBeginUpload> for BeginUpload {
    type Error = ValidationError;
    fn try_from(raw: RawBeginUpload) -> Result<Self, Self::Error> {
        let file = UploadSpec::from_raw(raw.target, raw.file)?;
        Self::new(raw.target, file)
    }
}

impl From<BeginUpload> for RawBeginUpload {
    fn from(request: BeginUpload) -> Self {
        Self {
            target: request.target,
            file: request.file.into(),
        }
    }
}

/// `apply_cleanup`: performs a cleanup; answer `cleanup_applied`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyCleanup {
    /// Cleanup; a `retention` target does not deserialize
    /// (`malformed_message`).
    pub target: CleanupAction,
    /// Deletions accepted or not (`deletions_not_allowed`).
    pub deletions: DeletionPolicy,
}

/// `cleanup_plan` and `cleanup_applied`: what a cleanup would remove or
/// removed, right after the `ack` of its request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanupReport {
    /// Answered request.
    pub request_id: RequestId,
    /// Cleanup.
    pub target: CleanupTarget,
    /// Messages, files and bytes.
    pub count: CleanupCount,
}

/// `storage`: view of the storage, right after the `ack` of
/// `fetch_storage` (F255).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageReport {
    /// Answered request.
    pub request_id: RequestId,
    /// Size of the database, in bytes.
    pub database_bytes: u64,
    /// Size of the files of the messages on the disk, in bytes.
    pub files_bytes: u64,
    /// Size of the GIF library on the disk, in bytes.
    pub gif_library_bytes: u64,
    /// Size of the profile pictures on the disk, in bytes (F299).
    pub avatars_bytes: u64,
    /// Size of the picture of the server on the disk, in bytes (F369).
    pub server_photo_bytes: u64,
    /// Size of the background image of the theme of the server on the disk, in
    /// bytes, 0 without one (F512). Its values are in `database_bytes`.
    pub server_theme_bytes: u64,
    /// Size of the pictures of the link previews on the disk, in bytes
    /// (F389).
    pub link_previews_bytes: u64,
    /// Conversations, messages, files and bytes of the direct messages
    /// (F369); their files also count in `files_bytes`.
    pub direct_messages: DirectStorage,
    /// Free space on the disk of the data folder, in bytes.
    pub disk_free_bytes: u64,
    /// Total space of this disk, in bytes.
    pub disk_total_bytes: u64,
    /// Current settings: in JSON, their four fields.
    #[serde(flatten)]
    pub limits: StorageLimits,
    /// Where `total_quota_bytes` comes from (F271).
    pub total_quota_source: QuotaSource,
    /// The `MAX_STORAGE_CHANNELS` heaviest channels at most; never a
    /// conversation.
    pub channels: Vec<ChannelStorage>,
    /// The `LARGEST_FILES` largest files, none of a conversation.
    pub largest: Vec<StoredFile>,
}

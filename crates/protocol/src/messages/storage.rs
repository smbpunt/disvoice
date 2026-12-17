//! Fields of the upload, storage and cleanup messages (F233, F255 to
//! F258).

use serde::{Deserialize, Serialize};

use crate::types::config::DeletionPolicy;
use crate::types::storage::{
    ChannelStorage, CleanupAction, CleanupCount, CleanupTarget, QuotaSource, StorageLimits,
    StoredFile,
};
use crate::types::upload::{UploadSpec, UploadTarget};
use crate::types::values::RequestId;

/// `begin_upload`: asks to send a file; answer `upload_ready`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BeginUpload {
    /// What the upload will become.
    pub target: UploadTarget,
    /// Announced file.
    pub file: UploadSpec,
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
    /// Free space on the disk of the data folder, in bytes.
    pub disk_free_bytes: u64,
    /// Total space of this disk, in bytes.
    pub disk_total_bytes: u64,
    /// Current settings: in JSON, their four fields.
    #[serde(flatten)]
    pub limits: StorageLimits,
    /// Where `total_quota_bytes` comes from (F271).
    pub total_quota_source: QuotaSource,
    /// The `MAX_STORAGE_CHANNELS` heaviest channels at most.
    pub channels: Vec<ChannelStorage>,
    /// The `LARGEST_FILES` largest files.
    pub largest: Vec<StoredFile>,
}

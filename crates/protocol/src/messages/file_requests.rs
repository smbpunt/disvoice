//! Requests added by protocol 6: files, GIF library, storage settings and
//! cleanups (F233 to F260).

use serde::{Deserialize, Serialize};

use crate::messages::gifs::{FetchGifs, ImportGif, RenameGif, SendGif};
use crate::messages::storage::{ApplyCleanup, BeginUpload};
use crate::types::files::FilePolicy;
use crate::types::gifs::{GifId, GifLibraryState};
use crate::types::ids::{ChannelId, UploadId};
use crate::types::storage::{CleanupTarget, Retention, StorageLimits};

/// Request of protocol 6, tagged by the `type` field; carried by
/// `ClientMessage::Files`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FileRequest {
    // --- Files (F233 to F239) ---
    /// Asks to send a file; answer `upload_ready`.
    BeginUpload(BeginUpload),
    /// Abandons an upload; what was received is erased.
    CancelUpload {
        /// Upload.
        upload_id: UploadId,
    },

    // --- GIF library (F248 to F254) ---
    /// Requests a page of GIFs; answer `gifs`.
    FetchGifs(FetchGifs),
    /// Sends a GIF of the library in a channel (F250).
    SendGif(SendGif),
    /// Brings an upload into the library (admins, F251).
    ImportGif(ImportGif),
    /// Renames a GIF of the library (admins).
    RenameGif(RenameGif),
    /// Removes a GIF from the library (admins).
    RemoveGif {
        /// GIF.
        gif_id: GifId,
    },

    // --- Storage settings and cleanups (admins, F236, F252, F255 to F259) ---
    /// Sets who can send files in a channel.
    SetChannelFiles {
        /// Targeted channel.
        channel_id: ChannelId,
        /// New setting.
        files: FilePolicy,
    },
    /// Sets the retention of a channel; applied right away.
    SetChannelRetention {
        /// Targeted channel.
        channel_id: ChannelId,
        /// Retention of the files.
        keep_files: Retention,
        /// Retention of the messages.
        keep_messages: Retention,
    },
    /// Sets the maximum size of a file and the quotas.
    SetStorageLimits(StorageLimits),
    /// Enables or disables the GIF library.
    SetGifLibrary {
        /// New state.
        state: GifLibraryState,
    },
    /// Requests the view of the storage; answer `storage`.
    FetchStorage,
    /// Asks what a cleanup would remove, without touching anything; answer
    /// `cleanup_plan`.
    PlanCleanup {
        /// Cleanup, `retention` included.
        target: CleanupTarget,
    },
    /// Performs a cleanup; answer `cleanup_applied`.
    ApplyCleanup(ApplyCleanup),
}

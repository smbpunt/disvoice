//! `fetch_storage` (F255): sizes of the database, of the files and of the
//! disk, heaviest channels and largest files.

use disvoice_protocol::{
    ChannelStorage, DirectStorage, ErrorCode, RequestId, ServerMessage, StorageReport, StoredFile,
    UserId,
};

use crate::files::BlobStore;
use crate::net::{Context, internal};
use crate::server_info::SettingsStore;
use crate::storage::StoreError;

/// What the database tells of the storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StorageUsage {
    /// Size of the database, in bytes.
    pub(crate) database_bytes: u64,
    /// Bytes of the contents on the disk (files and thumbnails), those of
    /// the GIF library included.
    pub(crate) files_bytes: u64,
    /// Bytes of the contents held by the GIF library, each content once,
    /// whether messages also carry it or not (F253).
    pub(crate) gif_library_bytes: u64,
    /// Bytes of the contents held by profile pictures, each content once
    /// (F255, F299).
    pub(crate) avatars_bytes: u64,
    /// Bytes of the picture of the server, enabled or not; 0 without one
    /// (F365).
    pub(crate) server_photo_bytes: u64,
    /// Bytes of the background image of the theme of the server; 0 without
    /// one (F512).
    pub(crate) server_theme_bytes: u64,
    /// Bytes of the contents held by pictures of link previews, each
    /// content once (F389).
    pub(crate) link_previews_bytes: u64,
    /// Weight of the direct messages, all conversations together (F369).
    pub(crate) direct: DirectStorage,
    /// The `MAX_STORAGE_CHANNELS` heaviest channels, heaviest first.
    pub(crate) channels: Vec<ChannelStorage>,
    /// The `LARGEST_FILES` largest files, largest first.
    pub(crate) largest: Vec<StoredFile>,
}

/// Reading of the storage.
pub(crate) trait StorageReader {
    /// View of the storage.
    fn storage_usage(&self) -> Result<StorageUsage, StoreError>;
}

/// Sends the view of the storage to the caller; the right is already
/// checked. A disk whose space is unknown reads 0 free of 0.
pub(crate) async fn send(
    context: &Context,
    user: UserId,
    request_id: RequestId,
) -> Result<(), ErrorCode> {
    let (usage, settings) = context
        .database
        .call(|store| Ok::<_, StoreError>((store.storage_usage()?, store.server_settings()?)))
        .await
        .map_err(internal)?
        .map_err(internal)?;
    let disk = context.files.blobs.space().await;
    let (disk_free_bytes, disk_total_bytes) = disk.map_or((0, 0), |disk| (disk.free, disk.total));
    let report = StorageReport {
        request_id,
        database_bytes: usage.database_bytes,
        files_bytes: usage.files_bytes,
        gif_library_bytes: usage.gif_library_bytes,
        avatars_bytes: usage.avatars_bytes,
        server_photo_bytes: usage.server_photo_bytes,
        server_theme_bytes: usage.server_theme_bytes,
        link_previews_bytes: usage.link_previews_bytes,
        direct_messages: usage.direct,
        disk_free_bytes,
        disk_total_bytes,
        limits: settings.limits,
        total_quota_source: context.total_quota.source(),
        channels: usage.channels,
        largest: usage.largest,
    };
    let message = ServerMessage::Storage(report);
    context.hub.send_to(user, message).await.map_err(internal)
}

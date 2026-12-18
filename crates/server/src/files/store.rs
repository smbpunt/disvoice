//! Uploads and stored files on the storage, to be run in one go on the
//! database thread. The traits are defined here, on the consumer side; who
//! may do what is decided by `rights`.

use disvoice_protocol::{
    BeginUpload, ChannelId, ErrorCode, FileId, FilePolicy, GifLibraryState, MessageId, Timestamp,
    UPLOAD_TTL_SECS, UploadId, UploadSpec, UploadTarget, UserId,
};

use super::blob::BlobHash;
use super::quota::{self, Asked, LimitRefusal, Usage};
use super::signature::Signature;
use crate::chat::ChannelLookup;
use crate::gifs::LibraryRefusal;
use crate::provisioning::Atomic;
use crate::rights::{self, Denied, SessionKey, Viewer};
use crate::server_info::SettingsStore;
use crate::storage::StoreError;

/// Part of an upload or of a file: the file itself, or the thumbnail of an
/// image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Part {
    /// The file.
    File,
    /// Its thumbnail.
    Thumbnail,
}

/// Where an upload goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Destination {
    /// A future message of this channel.
    Channel(ChannelId),
    /// The GIF library, by `import_gif` (F251).
    GifLibrary,
}

/// Upload to record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UploadDraft {
    /// Session that asks for it.
    pub(crate) owner: SessionKey,
    /// Where it goes.
    pub(crate) destination: Destination,
    /// Announced file.
    pub(crate) spec: UploadSpec,
    /// End of its life if it is attached to nothing (F233).
    pub(crate) expires_at: Timestamp,
}

/// Upload pending, with what was received of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PendingUpload {
    /// Identifier.
    pub(crate) id: UploadId,
    /// Session that asked for it.
    pub(crate) owner: SessionKey,
    /// Where it goes.
    pub(crate) destination: Destination,
    /// Announced file.
    pub(crate) spec: UploadSpec,
    /// Content of the file, once received.
    pub(crate) file: Option<BlobHash>,
    /// Signature of the file, once received (F249).
    pub(crate) signature: Signature,
    /// Content of the thumbnail, once received.
    pub(crate) thumbnail: Option<BlobHash>,
    /// End of its life if it is attached to nothing (F233).
    pub(crate) expires_at: Timestamp,
}

impl PendingUpload {
    /// May `caller` use it at `now`: theirs, and its 10 minutes not over,
    /// whether the sweep already went by or not (F233).
    fn usable(&self, caller: SessionKey, now: Timestamp) -> bool {
        rights::can_use_upload(caller, self.owner) && now < self.expires_at
    }

    /// Announced size of a part; `None` for the thumbnail of a non-image.
    fn size_of(&self, part: Part) -> Option<u64> {
        match part {
            Part::File => Some(self.spec.size.get()),
            Part::Thumbnail => self.spec.content.thumbnail_size().map(|size| size.get()),
        }
    }

    fn received(&self, part: Part) -> bool {
        match part {
            Part::File => self.file.is_some(),
            Part::Thumbnail => self.thumbnail.is_some(),
        }
    }

    /// File received, and its thumbnail if it has one.
    pub(crate) fn is_complete(&self) -> bool {
        self.file.is_some()
            && (self.spec.content.thumbnail_size().is_none() || self.thumbnail.is_some())
    }
}

/// Which uploads to remove.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UploadFilter {
    /// This upload (`cancel_upload`, once its owner is checked).
    One(UploadId),
    /// Those of a closed session.
    Session(SessionKey),
    /// Those whose life ended at this instant.
    ExpiredAt(Timestamp),
    /// All of them (start of the server: no session survives).
    All,
}

/// Reading of the uploads.
pub(crate) trait UploadReader {
    /// Upload by identifier.
    fn upload(&self, id: UploadId) -> Result<Option<PendingUpload>, StoreError>;
    /// Number of uploads pending for this session.
    fn pending_count(&self, owner: SessionKey) -> Result<usize, StoreError>;
}

/// Writing of the uploads.
pub(crate) trait UploadWriter {
    /// Records an upload.
    fn insert_upload(&mut self, draft: &UploadDraft) -> Result<UploadId, StoreError>;
    /// Notes a received part: the content `hash` of `size` bytes is
    /// recorded if new, then referenced by the upload if it still exists,
    /// with the signature of the file.
    fn record_part(
        &mut self,
        id: UploadId,
        part: Part,
        content: (&BlobHash, u64),
        signature: Signature,
    ) -> Result<(), StoreError>;
    /// Removes uploads; returns those removed.
    fn remove_uploads(&mut self, which: UploadFilter) -> Result<Vec<UploadId>, StoreError>;
}

/// Bytes counted against the quotas (F259).
pub(crate) trait UsageReader {
    /// Bytes of the contents on the disk (files, thumbnails).
    fn stored_bytes(&self) -> Result<u64, StoreError>;
    /// Bytes on the disk, plus the parts still to receive of the pending
    /// uploads.
    fn server_usage(&self) -> Result<u64, StoreError>;
    /// Size of the files of the messages of `user`, plus the files of their
    /// pending uploads, all sessions included.
    fn member_usage(&self, user: UserId) -> Result<u64, StoreError>;
}

/// Contents known to the database.
pub(crate) trait BlobIndex {
    /// Removes the contents that nothing references any more and returns
    /// them, to be erased from the disk.
    fn take_unreferenced(&mut self) -> Result<Vec<BlobHash>, StoreError>;
    /// All the known contents.
    fn blob_hashes(&self) -> Result<Vec<BlobHash>, StoreError>;
}

/// Stored file, with what decides who reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredBlob {
    /// Message that carries it.
    pub(crate) message: MessageId,
    /// Channel of that message.
    pub(crate) channel: ChannelId,
    /// Content of the file.
    pub(crate) file: BlobHash,
    /// Content of its thumbnail, for an image.
    pub(crate) thumbnail: Option<BlobHash>,
}

/// Reading of the files and of the file setting of the channels.
pub(crate) trait FileReader {
    /// Who sends files in this channel; `None` if it does not exist.
    fn file_policy(&self, channel: ChannelId) -> Result<Option<FilePolicy>, StoreError>;
    /// File by identifier.
    fn stored_file(&self, id: FileId) -> Result<Option<StoredBlob>, StoreError>;
}

/// Refused `begin_upload`.
#[derive(Debug, thiserror::Error)]
pub(crate) enum BeginError {
    /// Unknown or invisible channel.
    #[error("channel not found")]
    NotFound,
    /// Upload for the library refused (rights, library disabled, not a
    /// GIF).
    #[error(transparent)]
    Library(#[from] LibraryRefusal),
    /// Rights refusal (`files_not_allowed`, guest).
    #[error(transparent)]
    Denied(#[from] Denied),
    /// Size or number of uploads.
    #[error("limit reached: {0:?}")]
    Limit(LimitRefusal),
    /// Profile picture: not served yet (T108).
    #[error("profile pictures are not served yet")]
    AvatarNotServed,
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<BeginError> for ErrorCode {
    fn from(error: BeginError) -> Self {
        match error {
            BeginError::NotFound => ErrorCode::NotFound,
            BeginError::Library(refusal) => refusal.into(),
            BeginError::Denied(denied) => denied.into(),
            BeginError::Limit(refusal) => refusal.into(),
            BeginError::AvatarNotServed => ErrorCode::InvalidState,
            BeginError::Store(error) => crate::net::internal(error),
        }
    }
}

/// `begin_upload` (F233, F251, F259): in one transaction, checks in this
/// order the right to send files in the channel (or to import into the GIF
/// library), the size, the number of uploads of the session and the quotas,
/// then reserves the upload. The pending uploads count in the quotas: two
/// uploads asked at once never both pass under a quota that accepts only
/// one. An upload for the library is not in the member quota (F253).
pub(crate) fn begin<S>(
    store: &mut S,
    (owner, viewer): (SessionKey, Viewer),
    request: BeginUpload,
    now: Timestamp,
) -> Result<UploadId, BeginError>
where
    S: ChannelLookup
        + FileReader
        + UploadReader
        + UploadWriter
        + UsageReader
        + SettingsStore
        + Atomic,
{
    store.atomically(|store| {
        let settings = store.server_settings()?;
        let (target, file) = request.into_parts();
        let destination = destination(store, viewer, target, &file, settings.gif_library)?;
        let asked = Asked {
            size: file.size,
            thumbnail: file.content.thumbnail_size().map_or(0, |t| t.get()),
            pending: store.pending_count(owner)?,
            member_bound: rights::bound_by_member_quota(viewer.role),
        };
        let usage = Usage {
            server: store.server_usage()?,
            member: store.member_usage(owner.user)?,
        };
        quota::check(asked, settings.limits, usage).map_err(BeginError::Limit)?;
        let lifetime = i64::try_from(UPLOAD_TTL_SECS * 1000).unwrap_or(i64::MAX);
        let draft = UploadDraft {
            owner,
            destination,
            spec: file,
            expires_at: Timestamp(now.0.saturating_add(lifetime)),
        };
        Ok(store.insert_upload(&draft)?)
    })
}

/// Where `viewer` may send the upload of `file`: a channel where they
/// may send files (F236), or the library if they manage it, it is enabled
/// and the file is announced as a GIF (F251).
fn destination<S: ChannelLookup + FileReader>(
    store: &S,
    viewer: Viewer,
    target: UploadTarget,
    file: &UploadSpec,
    library: GifLibraryState,
) -> Result<Destination, BeginError> {
    match target {
        UploadTarget::Channel { channel_id } => {
            let policy = store
                .channel_policy(channel_id)?
                .ok_or(BeginError::NotFound)?;
            let files = store.file_policy(channel_id)?.ok_or(BeginError::NotFound)?;
            rights::authorize_files(viewer, channel_id, policy, files)?;
            Ok(Destination::Channel(channel_id))
        }
        UploadTarget::GifLibrary => {
            crate::gifs::admit_import(viewer.role, library, &file.content)?;
            Ok(Destination::GifLibrary)
        }
        UploadTarget::Avatar => Err(BeginError::AvatarNotServed),
    }
}

/// Why a part cannot be received.
#[derive(Debug, thiserror::Error)]
pub(crate) enum PartRefusal {
    /// Unknown upload, of another session, or a thumbnail for a non-image.
    #[error("upload not found")]
    NotFound,
    /// This part is already received.
    #[error("part already received")]
    Conflict,
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// `cancel_upload`: removes upload `id` if `caller` may use it; returns
/// what was removed (nothing for an unknown upload or another's).
pub(crate) fn cancel<S: UploadReader + UploadWriter + Atomic>(
    store: &mut S,
    caller: SessionKey,
    id: UploadId,
) -> Result<Vec<UploadId>, StoreError> {
    store.atomically(|store| {
        let upload = store.upload(id)?;
        match upload.filter(|upload| rights::can_use_upload(caller, upload.owner)) {
            Some(_) => store.remove_uploads(UploadFilter::One(id)),
            None => Ok(Vec::new()),
        }
    })
}

/// Announced size of a part that `caller` may send at `now`.
pub(crate) fn writable_part<S: UploadReader>(
    store: &S,
    (caller, now): (SessionKey, Timestamp),
    id: UploadId,
    part: Part,
) -> Result<u64, PartRefusal> {
    let upload = store.upload(id)?.ok_or(PartRefusal::NotFound)?;
    if !upload.usable(caller, now) {
        return Err(PartRefusal::NotFound);
    }
    let size = upload.size_of(part).ok_or(PartRefusal::NotFound)?;
    if upload.received(part) {
        return Err(PartRefusal::Conflict);
    }
    Ok(size)
}

/// Why an upload cannot be attached to a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UploadUse {
    /// Unknown, of another session, for another channel or target, or
    /// erased.
    Unknown,
    /// The file or its thumbnail is not received yet.
    Incomplete,
}

/// Upload `id` that `caller` may use at `now` for `destination`: attach it
/// to a message of a channel, or import it into the library.
pub(crate) fn ready_upload<S: UploadReader>(
    store: &S,
    (caller, now): (SessionKey, Timestamp),
    destination: Destination,
    id: UploadId,
) -> Result<Result<PendingUpload, UploadUse>, StoreError> {
    let Some(upload) = store.upload(id)? else {
        return Ok(Err(UploadUse::Unknown));
    };
    if !upload.usable(caller, now) || upload.destination != destination {
        return Ok(Err(UploadUse::Unknown));
    }
    if !upload.is_complete() {
        return Ok(Err(UploadUse::Incomplete));
    }
    Ok(Ok(upload))
}

/// Content of a part of file `id` that `viewer` may download now (F232);
/// `None` for an unknown file as for an unreadable one.
pub(crate) fn readable_file<S: FileReader + ChannelLookup>(
    store: &S,
    viewer: Viewer,
    id: FileId,
    part: Part,
) -> Result<Option<BlobHash>, StoreError> {
    let Some(stored) = store.stored_file(id)? else {
        return Ok(None);
    };
    let Some(policy) = store.channel_policy(stored.channel)? else {
        return Ok(None);
    };
    if !rights::can_read_file(viewer, policy, stored.message) {
        return Ok(None);
    }
    Ok(match part {
        Part::File => Some(stored.file),
        Part::Thumbnail => stored.thumbnail,
    })
}

#[cfg(test)]
mod tests;

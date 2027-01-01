//! Uploads and stored files on the storage, to be run in one go on the
//! database thread. The traits are defined here, on the consumer side; who
//! may do what is decided by `rights`.

mod begin;

use disvoice_protocol::{ChannelId, FileId, MessageId, Timestamp, UploadId, UploadSpec, UserId};

#[cfg(test)]
use begin::BeginError;
pub(crate) use begin::begin;

use super::blob::BlobHash;
use super::signature::Signature;
use super::transfers::{Transfer, Transfers};
use crate::chat::{ChannelLookup, admit_use, policy_for};
use crate::provisioning::Atomic;
use crate::rights::direct::Use;
use crate::rights::{self, SessionKey, Viewer};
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
    /// The profile picture of its sender, by `set_avatar` (F298).
    Avatar,
    /// The picture of the server, by `set_server_photo` (F361).
    ServerPhoto,
    /// The background image of the theme of the server, by
    /// `set_server_theme` (F506).
    ThemeBackground,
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
    /// Those of a member towards a conversation they left or were removed
    /// from (F320).
    Departure {
        /// Member who left.
        user: UserId,
        /// Conversation.
        channel: ChannelId,
    },
    /// All of them (start of the server: no session survives).
    All,
}

/// Reading of the uploads.
pub(crate) trait UploadReader {
    /// Upload by identifier.
    fn upload(&self, id: UploadId) -> Result<Option<PendingUpload>, StoreError>;
    /// Every pending upload.
    fn uploads(&self) -> Result<Vec<PendingUpload>, StoreError>;
    /// Number of uploads pending for this session.
    fn pending_count(&self, owner: SessionKey) -> Result<usize, StoreError>;
}

/// Writing of the uploads.
pub(crate) trait UploadWriter {
    /// Records an upload.
    fn insert_upload(&mut self, draft: &UploadDraft) -> Result<UploadId, StoreError>;
    /// Notes a received part: the content `hash` of `size` bytes is
    /// recorded if new, then referenced by the upload if it still exists,
    /// with the signature of the file. `false` if it is gone: nothing was kept.
    fn record_part(
        &mut self,
        id: UploadId,
        part: Part,
        content: (&BlobHash, u64),
        signature: Signature,
    ) -> Result<bool, StoreError>;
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
    /// Size of the files of the messages of `user`, of their profile
    /// picture, and of their pending uploads for a channel or a picture, all
    /// sessions included (F259, F299).
    fn member_usage(&self, user: UserId) -> Result<u64, StoreError>;
    /// Size of the profile picture of `user`; 0 without one.
    fn avatar_bytes(&self, user: UserId) -> Result<u64, StoreError>;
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

/// Reading of the files.
pub(crate) trait FileReader {
    /// File by identifier.
    fn stored_file(&self, id: FileId) -> Result<Option<StoredBlob>, StoreError>;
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
fn writable_part<S: UploadReader>(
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

/// Starts the reception of a part that `caller` may send at `now`; also returns
/// its announced size. On the database thread, where the uploads are cut: the
/// one that is checked here is known to the next cut (F607).
pub(crate) fn start_part<S: UploadReader>(
    (store, transfers): (&S, &Transfers),
    caller: (SessionKey, Timestamp),
    (id, part): (UploadId, Part),
) -> Result<(u64, Transfer), PartRefusal> {
    let size = writable_part(store, caller, id, part)?;
    // In progress on another connection.
    let transfer = transfers.start(id, part).ok_or(PartRefusal::Conflict)?;
    Ok((size, transfer))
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

/// Content of a part of file `id` that `user`, seen as `viewer`, may
/// download at `now` (F232, F330); `None` for an unknown file as for an
/// unreadable one, or one of a conversation switched off by the server
/// (F340).
pub(crate) fn readable_file<S: FileReader + ChannelLookup>(
    store: &S,
    (user, viewer): (UserId, Viewer),
    (id, part): (FileId, Part),
    now: Timestamp,
) -> Result<Option<BlobHash>, StoreError> {
    let Some(stored) = store.stored_file(id)? else {
        return Ok(None);
    };
    let Some(policy) = policy_for(store, stored.channel, user)? else {
        return Ok(None);
    };
    if !rights::can_read_file(viewer, policy, stored.message) {
        return Ok(None);
    }
    let place = (stored.channel, policy);
    if admit_use(store, place, (user, now), Use::Read)?.is_err() {
        return Ok(None);
    }
    Ok(match part {
        Part::File => Some(stored.file),
        Part::Thumbnail => stored.thumbnail,
    })
}

#[cfg(test)]
mod tests;

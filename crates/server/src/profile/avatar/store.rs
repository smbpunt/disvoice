//! Profile pictures on the storage (F298 to F303), to be run in one go on
//! the database thread. The traits are defined here, on the consumer side;
//! who may do what is decided by `rights`. A picture is a content of
//! `blobs` referenced by its member, like a file by its message: it leaves
//! the disk with its last reference, never through a cleanup or the
//! retention.

use disvoice_protocol::{AvatarId, AvatarSize, ErrorCode, Timestamp, UploadId, UserId};

use crate::chat::ChannelLookup;
use crate::files::{
    BlobHash, Destination, UploadFilter, UploadReader, UploadUse, UploadWriter, ready_upload,
};
use crate::members::{Reader, TraceReader, acquaintance_now};
use crate::moderation::UserDirectory;
use crate::provisioning::Atomic;
use crate::rights::{
    Met, PartDisabled, ProfileRefusal, SessionKey, authorize_avatar_removal, can_read_avatars,
    require_part,
};
use crate::roles::RolesReader;
use crate::server_info::SettingsStore;
use crate::server_photo::{ServerPhotoReader, readable_server_photo};
use crate::storage::StoreError;

/// Reading of the pictures.
pub(crate) trait AvatarReader {
    /// Identifier of the picture of this user; `None`: none.
    fn avatar_of(&self, user: UserId) -> Result<Option<AvatarId>, StoreError>;
    /// Content of the current picture of this identifier, and whose it is;
    /// `None` for an identifier unknown, replaced or removed.
    fn avatar_content(&self, id: &AvatarId) -> Result<Option<(UserId, BlobHash)>, StoreError>;
}

/// Writing of the pictures.
pub(crate) trait AvatarWriter {
    /// Gives this known user the picture `content` of `size` bytes, under a
    /// new identifier drawn at random and returned; the previous picture
    /// loses its reference.
    fn put_avatar(
        &mut self,
        user: UserId,
        content: &BlobHash,
        size: AvatarSize,
    ) -> Result<AvatarId, StoreError>;
    /// Removes the picture of this user; `false` if they had none.
    fn clear_avatar(&mut self, user: UserId) -> Result<bool, StoreError>;
}

/// Refusal of a picture operation.
#[derive(Debug, thiserror::Error)]
pub(crate) enum AvatarError {
    /// Unknown user, or no picture to remove.
    #[error("no such picture")]
    NotFound,
    /// Upload unknown, of another session, for another target, or expired.
    #[error("unknown upload")]
    UnknownUpload,
    /// Upload not received whole yet.
    #[error("upload incomplete")]
    Incomplete,
    /// The role or the parts enabled forbid it.
    #[error(transparent)]
    Refused(#[from] ProfileRefusal),
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<PartDisabled> for AvatarError {
    fn from(disabled: PartDisabled) -> Self {
        AvatarError::Refused(disabled.into())
    }
}

impl From<AvatarError> for ErrorCode {
    fn from(error: AvatarError) -> Self {
        match error {
            AvatarError::NotFound => ErrorCode::NotFound,
            AvatarError::UnknownUpload => ErrorCode::UnknownUpload,
            AvatarError::Incomplete => ErrorCode::UploadIncomplete,
            AvatarError::Refused(refusal) => refusal.into(),
            AvatarError::Store(error) => crate::net::internal(error),
        }
    }
}

/// What `set_avatar` or `set_server_photo` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Attached {
    /// The upload is the new picture, under this identifier.
    Set(AvatarId),
    /// The file is neither a PNG, a JPEG nor a WebP: the upload is removed
    /// (`not_an_image`), its content left to the next collection.
    NotAnImage,
}

/// `set_avatar` of upload `id` by `caller` at `now` (F298), in one
/// transaction, refusals in the order of the protocol: unknown upload (of
/// another session, for another target, expired), not received whole,
/// pictures disabled (F312), then the twelve first bytes, noted at
/// reception. Accepted, the upload becomes the picture of its member and
/// leaves the pending ones.
pub(crate) fn attach<S>(
    store: &mut S,
    (caller, now): (SessionKey, Timestamp),
    id: UploadId,
) -> Result<Attached, AvatarError>
where
    S: UploadReader + UploadWriter + SettingsStore + AvatarWriter + Atomic,
{
    store.atomically(|store| {
        let upload = match ready_upload(store, (caller, now), Destination::Avatar, id)? {
            Ok(upload) => upload,
            Err(UploadUse::Unknown) => return Err(AvatarError::UnknownUpload),
            Err(UploadUse::Incomplete) => return Err(AvatarError::Incomplete),
        };
        require_part(store.server_settings()?.profile_features.photos)?;
        store.remove_uploads(UploadFilter::One(id))?;
        if !upload.signature.is_profile_picture() {
            return Ok(Attached::NotAnImage);
        }
        let content = upload.file.ok_or(AvatarError::Incomplete)?;
        let size = AvatarSize::new(upload.spec.size.get())
            .map_err(|error| StoreError::Corrupt(error.to_string()))?;
        Ok(Attached::Set(store.put_avatar(
            caller.user,
            &content,
            size,
        )?))
    })
}

/// `remove_avatar` of `target` by `caller` (F302), in one transaction: the
/// right first (own picture while pictures are enabled, another's by managing
/// the members), then the target, then its picture.
pub(crate) fn remove<S>(
    store: &mut S,
    caller: UserId,
    (target, met): (UserId, Met),
) -> Result<(), AvatarError>
where
    S: SettingsStore + RolesReader + UserDirectory + AvatarWriter + Atomic,
{
    store.atomically(|store| {
        let photos = store.server_settings()?.profile_features.photos;
        authorize_avatar_removal(&*store.roles_now()?, caller, (target, met), photos)?;
        store.user_by_id(target)?.ok_or(AvatarError::NotFound)?;
        if !store.clear_avatar(target)? {
            return Err(AvatarError::NotFound);
        }
        Ok(())
    })
}

/// Content of picture `id`, for `GET /avatars/<id>` (F303, F365); `None`
/// for an identifier unknown, replaced or removed, as for the picture of a
/// member while profile pictures are disabled (F312), or whom `reader` has no
/// way to know (F602), and for that of the server while it is disabled (F366):
/// each state leaves the other picture alone.
pub(crate) fn readable_avatar<S>(
    store: &S,
    reader: Reader<'_>,
    id: &AvatarId,
) -> Result<Option<BlobHash>, StoreError>
where
    S: SettingsStore + AvatarReader + ServerPhotoReader + RolesReader + ChannelLookup + TraceReader,
{
    if let Some((owner, content)) = store.avatar_content(id)? {
        let photos = store.server_settings()?.profile_features.photos;
        let readable =
            can_read_avatars(photos) && acquaintance_now(store, reader, owner)?.is_named();
        return Ok(readable.then_some(content));
    }
    readable_server_photo(store, id)
}

#[cfg(test)]
mod tests;

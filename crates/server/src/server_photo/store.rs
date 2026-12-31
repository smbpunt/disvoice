//! The picture of the server on the storage (F361 to F366), to be run in one
//! go on the database thread. The traits are defined here, on the consumer
//! side; who may do what is decided by `rights`. The picture is a content of
//! `blobs` referenced by the settings, like that of a member by its row: it
//! leaves the disk with its last reference, never through a cleanup or the
//! retention.

use disvoice_protocol::{AvatarId, AvatarSize, ErrorCode, FeatureState, Timestamp, UploadId};

use crate::files::{BlobHash, Destination, UploadFilter, UploadReader, UploadUse, UploadWriter};
use crate::profile::Attached;
use crate::provisioning::Atomic;
use crate::rights::{
    Denied, Powers, ServerPhotoDisabled, SessionKey, authorize_server_photo, require_server_photo,
    shown_server_photo,
};
use crate::server_info::SettingsStore;
use crate::storage::StoreError;

/// The picture of the server as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredPhoto {
    /// Public identifier, drawn at each new picture.
    pub(crate) id: AvatarId,
    /// Content on the disk.
    pub(crate) content: BlobHash,
    /// Size of that content.
    pub(crate) size: AvatarSize,
}

/// Reading of the picture of the server.
pub(crate) trait ServerPhotoReader {
    /// The stored picture, whether it is shown or not; `None`: none.
    fn server_photo(&self) -> Result<Option<StoredPhoto>, StoreError>;
}

/// Writing of the picture of the server.
pub(crate) trait ServerPhotoWriter {
    /// Makes `content` of `size` bytes the picture, under a new identifier
    /// drawn at random and returned; the previous one loses its reference.
    fn put_server_photo(
        &mut self,
        content: &BlobHash,
        size: AvatarSize,
    ) -> Result<AvatarId, StoreError>;
    /// Removes the picture; `false` if there was none.
    fn clear_server_photo(&mut self) -> Result<bool, StoreError>;
}

/// Writing of `server_photo` of the configuration file (F367).
pub(crate) trait ServerPhotoSwitch {
    /// Stores whether the picture is enabled; the picture itself is kept.
    fn set_server_photo_state(&mut self, state: FeatureState) -> Result<(), StoreError>;
}

/// Refusal of an operation on the picture of the server.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ServerPhotoError {
    /// No picture to remove.
    #[error("no picture of the server")]
    NotFound,
    /// Upload unknown, of another session, for another target, or expired.
    #[error("unknown upload")]
    UnknownUpload,
    /// Upload not received whole yet.
    #[error("upload incomplete")]
    Incomplete,
    /// The role does not allow it.
    #[error(transparent)]
    Denied(#[from] Denied),
    /// The server disables the picture (F366).
    #[error(transparent)]
    Disabled(#[from] ServerPhotoDisabled),
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<ServerPhotoError> for ErrorCode {
    fn from(error: ServerPhotoError) -> Self {
        match error {
            ServerPhotoError::NotFound => ErrorCode::NotFound,
            ServerPhotoError::UnknownUpload => ErrorCode::UnknownUpload,
            ServerPhotoError::Incomplete => ErrorCode::UploadIncomplete,
            ServerPhotoError::Denied(denied) => denied.into(),
            ServerPhotoError::Disabled(disabled) => disabled.into(),
            ServerPhotoError::Store(error) => crate::net::internal(error),
        }
    }
}

/// `set_server_photo` of upload `id` by session `caller` with these powers at
/// `now` (F361), in one transaction, refusals in the order of the protocol:
/// the role, the upload (unknown, of another session, for another target,
/// expired), not received whole, the picture disabled (F366), then the
/// twelve first bytes, noted at reception; nothing is decoded. Accepted,
/// the upload becomes the picture and leaves the pending ones.
pub(crate) fn attach<S>(
    store: &mut S,
    (caller, powers, now): (SessionKey, Powers, Timestamp),
    id: UploadId,
) -> Result<Attached, ServerPhotoError>
where
    S: UploadReader + UploadWriter + SettingsStore + ServerPhotoWriter + Atomic,
{
    store.atomically(|store| {
        authorize_server_photo(powers)?;
        let ready = crate::files::ready_upload(store, (caller, now), Destination::ServerPhoto, id)?;
        let upload = match ready {
            Ok(upload) => upload,
            Err(UploadUse::Unknown) => return Err(ServerPhotoError::UnknownUpload),
            Err(UploadUse::Incomplete) => return Err(ServerPhotoError::Incomplete),
        };
        require_server_photo(store.server_settings()?.server_photo)?;
        store.remove_uploads(UploadFilter::One(id))?;
        if !upload.signature.is_profile_picture() {
            return Ok(Attached::NotAnImage);
        }
        let content = upload.file.ok_or(ServerPhotoError::Incomplete)?;
        let size = AvatarSize::new(upload.spec.size.get())
            .map_err(|error| StoreError::Corrupt(error.to_string()))?;
        Ok(Attached::Set(store.put_server_photo(&content, size)?))
    })
}

/// `remove_server_photo` by a caller with these powers (F362), in one
/// transaction: the role, the picture disabled (F366), then the picture
/// (`not_found` without one).
pub(crate) fn remove<S>(store: &mut S, powers: Powers) -> Result<(), ServerPhotoError>
where
    S: SettingsStore + ServerPhotoWriter + Atomic,
{
    store.atomically(|store| {
        authorize_server_photo(powers)?;
        require_server_photo(store.server_settings()?.server_photo)?;
        if !store.clear_server_photo()? {
            return Err(ServerPhotoError::NotFound);
        }
        Ok(())
    })
}

/// The picture of the server as every session is shown it (F363, F366).
pub(crate) fn shown<S>(store: &S) -> Result<Option<AvatarId>, StoreError>
where
    S: SettingsStore + ServerPhotoReader,
{
    let stored = store.server_photo()?.map(|photo| photo.id);
    Ok(shown_server_photo(
        store.server_settings()?.server_photo,
        stored,
    ))
}

/// Content of the picture of the server if `id` is its shown identifier,
/// for `GET /avatars/<id>` (F365); `None` for another identifier, a
/// replaced or removed picture, and while it is disabled (F366).
pub(crate) fn readable_server_photo<S>(
    store: &S,
    id: &AvatarId,
) -> Result<Option<BlobHash>, StoreError>
where
    S: SettingsStore + ServerPhotoReader,
{
    let Some(stored) = store.server_photo()? else {
        return Ok(None);
    };
    let state = store.server_settings()?.server_photo;
    let shown = shown_server_photo(state, Some(stored.id));
    Ok((shown.as_ref() == Some(id)).then_some(stored.content))
}

#[cfg(test)]
mod tests;

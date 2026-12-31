//! The theme of the server on the storage (F506, F507, F512), to be run in
//! one go on the database thread. The traits are defined here, on the
//! consumer side; who may do what is decided by `rights`. The background
//! image is a content of `blobs` referenced by the theme: it leaves the disk
//! with its last reference, never through a cleanup or the retention.

use disvoice_protocol::{
    BackgroundSize, ErrorCode, ServerTheme, ThemeBackground, ThemeId, ThemeValues, Timestamp,
    UploadContent, UploadId,
};

use super::check::{AnnouncedImage, CheckedImage, CheckedValues};
use crate::files::{
    BlobHash, Destination, LimitRefusal, PendingUpload, UploadFilter, UploadReader, UploadUse,
    UploadWriter, Usage, UsageReader, check_stored, ready_upload,
};
use crate::provisioning::Atomic;
use crate::rights::{Denied, Powers, SessionKey, authorize_server_theme};
use crate::server_info::SettingsStore;
use crate::storage::StoreError;

/// Background image as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredBackground {
    /// Content on the disk.
    pub(crate) content: BlobHash,
    /// What the clients are told of it.
    pub(crate) image: ThemeBackground,
}

/// The theme of the server as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredTheme {
    /// Public identifier, drawn at each import.
    pub(crate) id: ThemeId,
    /// Values, checked when they came in; never again, since a theme of an
    /// older format stays (F513).
    pub(crate) values: ThemeValues,
    /// Background image, if it has one.
    pub(crate) background: Option<StoredBackground>,
}

impl StoredTheme {
    /// The theme as the clients receive it.
    pub(crate) fn into_public(self) -> ServerTheme {
        ServerTheme {
            id: self.id,
            values: self.values,
            background: self.background.map(|background| background.image),
        }
    }
}

/// Reading of the theme of the server.
pub(crate) trait ServerThemeReader {
    /// The identifier of the theme alone, for the state of the server;
    /// `None`: no theme.
    fn server_theme_id(&self) -> Result<Option<ThemeId>, StoreError>;
    /// The whole theme; `None`: none.
    fn server_theme(&self) -> Result<Option<StoredTheme>, StoreError>;
}

/// Writing of the theme of the server.
pub(crate) trait ServerThemeWriter {
    /// Replaces the theme, under a new identifier drawn at random and
    /// returned; the previous image loses its reference.
    fn put_server_theme(
        &mut self,
        values: &ThemeValues,
        background: Option<&StoredBackground>,
    ) -> Result<ThemeId, StoreError>;
    /// Removes the theme; `false` if there was none.
    fn clear_server_theme(&mut self) -> Result<bool, StoreError>;
}

/// Refusal of a change of the theme of the server.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ServerThemeError {
    /// No theme to remove.
    #[error("no theme of the server")]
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
    /// The total quota is exceeded.
    #[error("limit reached: {0:?}")]
    Limit(LimitRefusal),
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<ServerThemeError> for ErrorCode {
    fn from(error: ServerThemeError) -> Self {
        match error {
            ServerThemeError::NotFound => ErrorCode::NotFound,
            ServerThemeError::UnknownUpload => ErrorCode::UnknownUpload,
            ServerThemeError::Incomplete => ErrorCode::UploadIncomplete,
            ServerThemeError::Denied(denied) => denied.into(),
            ServerThemeError::Limit(refusal) => refusal.into(),
            ServerThemeError::Store(error) => crate::net::internal(error),
        }
    }
}

/// Upload `id` if `caller` may make it a background image at `now`, with its
/// content.
fn ready_background<S: UploadReader>(
    store: &S,
    requester: (SessionKey, Timestamp),
    id: UploadId,
) -> Result<(PendingUpload, BlobHash), ServerThemeError> {
    let upload = match ready_upload(store, requester, Destination::ThemeBackground, id)? {
        Ok(upload) => upload,
        Err(UploadUse::Unknown) => return Err(ServerThemeError::UnknownUpload),
        Err(UploadUse::Incomplete) => return Err(ServerThemeError::Incomplete),
    };
    let content = upload.file.clone().ok_or(ServerThemeError::Incomplete)?;
    Ok((upload, content))
}

/// What the clients are told of the image of `upload`.
fn image_of(upload: &PendingUpload) -> Result<ThemeBackground, StoreError> {
    let UploadContent::Background { format, dimensions } = upload.spec.content else {
        return Err(StoreError::Corrupt("not a background image".into()));
    };
    let size = BackgroundSize::new(upload.spec.size.get())
        .map_err(|error| StoreError::Corrupt(error.to_string()))?;
    Ok(ThemeBackground {
        size,
        format,
        dimensions,
    })
}

/// The image `caller` announced with upload `id`, once received: its content
/// is to be read and checked before [`put`].
pub(crate) fn announced_image<S: UploadReader>(
    store: &S,
    requester: (SessionKey, Timestamp),
    id: UploadId,
) -> Result<AnnouncedImage, ServerThemeError> {
    let (upload, content) = ready_background(store, requester, id)?;
    let image = image_of(&upload)?;
    Ok(AnnouncedImage {
        upload: id,
        content,
        format: image.format,
        dimensions: image.dimensions,
    })
}

/// `set_server_theme` by session `caller` with these powers at `now`, its values
/// and its image already checked, in one transaction: the role, the upload
/// again (it may have ended meanwhile), then the total quota, which the image
/// already counts in. Accepted, the upload becomes the image and leaves the
/// pending ones; refused, nothing changes.
pub(crate) fn put<S>(
    store: &mut S,
    (caller, powers, now): (SessionKey, Powers, Timestamp),
    values: &CheckedValues,
    image: Option<&CheckedImage>,
) -> Result<ThemeId, ServerThemeError>
where
    S: UploadReader + UploadWriter + UsageReader + SettingsStore + ServerThemeWriter + Atomic,
{
    store.atomically(|store| {
        authorize_server_theme(powers)?;
        let background = match image {
            Some(checked) => Some(take_background(store, (caller, now), checked)?),
            None => None,
        };
        Ok(store.put_server_theme(values.text(), background.as_ref())?)
    })
}

/// Takes the checked image out of the pending uploads.
fn take_background<S>(
    store: &mut S,
    requester: (SessionKey, Timestamp),
    checked: &CheckedImage,
) -> Result<StoredBackground, ServerThemeError>
where
    S: UploadReader + UploadWriter + UsageReader + SettingsStore,
{
    let (upload, content) = ready_background(store, requester, checked.upload)?;
    if content != checked.content {
        return Err(ServerThemeError::UnknownUpload);
    }
    let usage = Usage {
        server: store.server_usage()?,
        member: 0,
    };
    let limits = store.server_settings()?.limits;
    // In no quota of a member (F512).
    check_stored(upload.spec.size, false, limits, usage).map_err(ServerThemeError::Limit)?;
    let image = image_of(&upload)?;
    store.remove_uploads(UploadFilter::One(checked.upload))?;
    Ok(StoredBackground { content, image })
}

/// `remove_server_theme` by a caller with these powers, in one transaction: the
/// role, then the theme (`not_found` without one).
pub(crate) fn remove<S>(store: &mut S, powers: Powers) -> Result<(), ServerThemeError>
where
    S: ServerThemeWriter + Atomic,
{
    store.atomically(|store| {
        authorize_server_theme(powers)?;
        if !store.clear_server_theme()? {
            return Err(ServerThemeError::NotFound);
        }
        Ok(())
    })
}

/// Content of the background image if `id` is the current theme, for
/// `GET /themes/<id>`; `None` for another identifier, a theme replaced or
/// removed, and one without image.
pub(crate) fn readable_background<S: ServerThemeReader>(
    store: &S,
    id: ThemeId,
) -> Result<Option<BlobHash>, StoreError> {
    let current = store.server_theme()?.filter(|theme| theme.id == id);
    Ok(current
        .and_then(|theme| theme.background)
        .map(|background| background.content))
}

/// Bytes of the background image, 0 without one. The values are not in them:
/// they weigh in the database (F512).
pub(crate) fn background_bytes<S: ServerThemeReader>(store: &S) -> Result<u64, StoreError> {
    let background = store.server_theme()?.and_then(|theme| theme.background);
    Ok(background.map_or(0, |background| background.image.size.get()))
}

#[cfg(test)]
mod tests;

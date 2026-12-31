//! Management of the library by the admins (F251), to be run in one go on
//! the database thread: import a GIF received for it, rename one, remove
//! one. The right is judged by the caller in the same job (`rights`); a removed GIF stays in
//! the messages already sent, which reference its content themselves.

use disvoice_protocol::{ErrorCode, GifId, GifName, ImportGif, Timestamp};

use super::intake::{GifEntry, entry_of_upload};
use super::rules::{LibraryRefusal, require_enabled};
use crate::files::{
    Destination, UploadFilter, UploadReader, UploadUse, UploadWriter, ready_upload,
};
use crate::net::internal;
use crate::provisioning::Atomic;
use crate::rights::SessionKey;
use crate::server_info::SettingsStore;
use crate::storage::StoreError;

/// Did the targeted GIF exist?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Presence {
    /// It is in the library, and was changed.
    Found,
    /// Unknown, or removed.
    Missing,
}

/// What an import does to a GIF of the same content removed by an admin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Removed {
    /// It comes back with the new name: an admin imports it (F251).
    Revive,
    /// It stays out: a file of the drop folder (F274).
    StaysOut,
}

/// Writing of the library by its admins.
pub(crate) trait LibraryAdmin {
    /// Brings a GIF into the library: a new content enters it, a removed
    /// one comes back with this name or stays out, by `removed`; one
    /// already there stays as it is, name included.
    fn import_gif(&mut self, entry: &GifEntry, removed: Removed) -> Result<(), StoreError>;
    /// Renames a GIF of the library.
    fn rename_gif(&mut self, id: &GifId, name: &GifName) -> Result<Presence, StoreError>;
    /// Removes a GIF from the library; its contents lose its references.
    fn remove_gif(&mut self, id: &GifId) -> Result<Presence, StoreError>;
}

/// Refused `import_gif`.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ImportError {
    /// The library is disabled.
    #[error(transparent)]
    Library(#[from] LibraryRefusal),
    /// Upload unknown, of another session, for a channel, or expired.
    #[error("unknown upload")]
    Unknown,
    /// The file or its thumbnail is not received yet.
    #[error("upload incomplete")]
    Incomplete,
    /// The received file is not a GIF by its signature.
    #[error("not a GIF")]
    NotAGif,
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<ImportError> for ErrorCode {
    fn from(error: ImportError) -> Self {
        match error {
            ImportError::Library(refusal) => refusal.into(),
            ImportError::Unknown => ErrorCode::UnknownUpload,
            ImportError::Incomplete => ErrorCode::UploadIncomplete,
            ImportError::NotAGif => ErrorCode::NotAGif,
            ImportError::Store(error) => internal(error),
        }
    }
}

/// `import_gif` (F251): while the library is enabled, the upload of
/// `session` for the library, complete and a GIF by its signature, enters
/// the library under `request.name`, then disappears; all in one
/// transaction. The right is checked by the caller.
pub(crate) fn import<S>(
    store: &mut S,
    (session, now): (SessionKey, Timestamp),
    request: &ImportGif,
) -> Result<(), ImportError>
where
    S: UploadReader + UploadWriter + LibraryAdmin + SettingsStore + Atomic,
{
    store.atomically(|store| {
        require_enabled(store.server_settings()?.gif_library)?;
        let found = ready_upload(
            store,
            (session, now),
            Destination::GifLibrary,
            request.upload_id,
        )?;
        let upload = match found {
            Ok(upload) => upload,
            Err(UploadUse::Unknown) => return Err(ImportError::Unknown),
            Err(UploadUse::Incomplete) => return Err(ImportError::Incomplete),
        };
        let entry = entry_of_upload(&upload, request.name.clone()).ok_or(ImportError::NotAGif)?;
        store.import_gif(&entry, Removed::Revive)?;
        store.remove_uploads(UploadFilter::One(upload.id))?;
        Ok(())
    })
}

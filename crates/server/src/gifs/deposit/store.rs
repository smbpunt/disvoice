//! A GIF of the drop folder on the database thread (F274): what would
//! become of it, asked before its copy (`foresee`), then, in one
//! transaction, the same question asked again and the import of the
//! library (`LibraryAdmin::import_gif`, the one of the admins), a removed
//! GIF staying out.

use super::super::admin::{LibraryAdmin, Removed};
use super::super::intake::GifEntry;
use super::rules::{Refusal, admissible};
use crate::files::{BlobHash, UsageReader};
use crate::provisioning::Atomic;
use crate::server_info::SettingsStore;
use crate::storage::StoreError;

/// What the drop folder needs of the storage besides the import itself.
pub(crate) trait DepositStore {
    /// Is `file` the content of a GIF of the library, removed or not?
    fn knows_gif(&self, file: &BlobHash) -> Result<bool, StoreError>;
    /// Records the content `hash` of `size` bytes, if new; unreferenced, it
    /// is erased by the next sweep of the contents.
    fn record_blob(&mut self, hash: &BlobHash, size: u64) -> Result<(), StoreError>;
}

/// A GIF of the folder, its contents written on the disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Dropped {
    /// What enters the library.
    pub(crate) entry: GifEntry,
    /// Size of its thumbnail.
    pub(crate) thumbnail_size: u64,
}

/// Why a GIF of the folder stays out of the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Out {
    /// Its content is already known to the library, removed or not.
    Known,
    /// The rules keep it out.
    Refused(Refusal),
}

/// What became of a GIF of the folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Admission {
    /// It entered the library.
    Imported,
    /// It did not.
    Out(Out),
}

/// Before the copy of a file whose content is `file`, of `sizes` (file,
/// thumbnail): what would become of it now, `None` if it would enter.
pub(crate) fn foresee<S>(
    store: &S,
    file: &BlobHash,
    sizes: (u64, u64),
) -> Result<Option<Out>, StoreError>
where
    S: DepositStore + SettingsStore + UsageReader,
{
    if store.knows_gif(file)? {
        return Ok(Some(Out::Known));
    }
    let settings = store.server_settings()?;
    let state = (settings.gif_library, settings.limits);
    let refused = admissible(state, store.server_usage()?, sizes).err();
    Ok(refused.map(Out::Refused))
}

/// Brings `dropped` into the library if the rules let it in; its contents
/// are recorded in any case, so that a refused one is erased by the sweep
/// that follows unless something else holds it.
pub(crate) fn admit<S>(store: &mut S, dropped: &Dropped) -> Result<Admission, StoreError>
where
    S: DepositStore + LibraryAdmin + SettingsStore + UsageReader + Atomic,
{
    let admission = store.atomically(|store| enter(store, dropped))?;
    record(store, dropped)?;
    Ok(admission)
}

/// Records the contents of `dropped`, if new.
fn record<S: DepositStore>(store: &mut S, dropped: &Dropped) -> Result<(), StoreError> {
    let entry = &dropped.entry;
    store.record_blob(&entry.file, entry.size.get())?;
    store.record_blob(&entry.thumbnail, dropped.thumbnail_size)
}

/// The transaction: a known content first, then the rules (the quota with
/// what is counted now, the GIF's contents not recorded yet), then the
/// import, its contents recorded before the GIF that references them.
fn enter<S>(store: &mut S, dropped: &Dropped) -> Result<Admission, StoreError>
where
    S: DepositStore + LibraryAdmin + SettingsStore + UsageReader,
{
    let entry = &dropped.entry;
    let sizes = (entry.size.get(), dropped.thumbnail_size);
    if let Some(out) = foresee(store, &entry.file, sizes)? {
        return Ok(Admission::Out(out));
    }
    record(store, dropped)?;
    store.import_gif(entry, Removed::StaysOut)?;
    Ok(Admission::Imported)
}

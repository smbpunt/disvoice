//! The GIF library in memory: what enters it, what its admins change, and
//! the contents it holds. Identifiers are numbered, not drawn: the tests
//! only need them distinct.

use disvoice_protocol::{GifId, GifName};

use super::MemoryStore;
use crate::files::BlobHash;
use crate::gifs::{DepositStore, GifEntry, GifIntake, LibraryAdmin, Presence, Removed};
use crate::storage::StoreError;

/// GIF of the library.
#[derive(Debug, Clone)]
pub(crate) struct MemoryGif {
    id: GifId,
    entry: GifEntry,
    sends: u64,
    removed: bool,
}

impl MemoryStore {
    /// Is `hash` a content of a GIF of the library, not removed?
    pub(super) fn is_in_library(&self, hash: &BlobHash) -> bool {
        let live = self.files.gifs.iter().filter(|gif| !gif.removed);
        live.into_iter()
            .any(|gif| gif.entry.file == *hash || gif.entry.thumbnail == *hash)
    }

    /// Is `file` the content of a GIF of the library, not removed?
    pub(super) fn is_live_gif(&self, file: &BlobHash) -> bool {
        let gifs = self.files.gifs.iter();
        gifs.into_iter()
            .any(|gif| !gif.removed && gif.entry.file == *file)
    }

    /// Bytes of the contents of the library, each content once.
    pub(super) fn library_bytes(&self) -> u64 {
        let blobs = self.files.blobs.iter();
        let held = blobs.filter(|(hash, _)| self.is_in_library(hash));
        held.map(|(_, size)| size).sum()
    }

    /// Names, identifiers and send counts of the GIFs of the library.
    #[cfg(test)]
    pub(crate) fn library_counts(&self) -> Vec<(String, GifId, u64)> {
        let live = self.files.gifs.iter().filter(|gif| !gif.removed);
        let counts = live.map(|gif| {
            (
                gif.entry.name.as_str().to_owned(),
                gif.id.clone(),
                gif.sends,
            )
        });
        counts.collect()
    }

    fn gif_mut(&mut self, id: &GifId) -> Option<&mut MemoryGif> {
        let mut live = self.files.gifs.iter_mut().filter(|gif| !gif.removed);
        live.find(|gif| gif.id == *id)
    }

    fn insert_gif(&mut self, entry: &GifEntry, sends: u64) -> Result<(), StoreError> {
        let number = self.files.gifs.len() + 1;
        let id = GifId::new(format!("m{number}"))
            .map_err(|error| StoreError::Corrupt(error.to_string()))?;
        self.files.gifs.push(MemoryGif {
            id,
            entry: entry.clone(),
            sends,
            removed: false,
        });
        Ok(())
    }

    fn same_content(&mut self, entry: &GifEntry) -> Option<&mut MemoryGif> {
        let mut gifs = self.files.gifs.iter_mut();
        gifs.find(|gif| gif.entry.file == entry.file)
    }
}

impl GifIntake for MemoryStore {
    fn admit_gif(&mut self, entry: &GifEntry) -> Result<(), StoreError> {
        match self.same_content(entry) {
            Some(gif) if !gif.removed => gif.sends += 1,
            Some(_) => {}
            None => self.insert_gif(entry, 1)?,
        }
        Ok(())
    }
}

impl LibraryAdmin for MemoryStore {
    fn import_gif(&mut self, entry: &GifEntry, removed: Removed) -> Result<(), StoreError> {
        match self.same_content(entry) {
            Some(gif) if gif.removed && removed == Removed::Revive => {
                gif.entry = entry.clone();
                gif.removed = false;
            }
            Some(_) => {}
            None => self.insert_gif(entry, 0)?,
        }
        Ok(())
    }

    fn rename_gif(&mut self, id: &GifId, name: &GifName) -> Result<Presence, StoreError> {
        Ok(match self.gif_mut(id) {
            Some(gif) => {
                gif.entry.name = name.clone();
                Presence::Found
            }
            None => Presence::Missing,
        })
    }

    fn remove_gif(&mut self, id: &GifId) -> Result<Presence, StoreError> {
        Ok(match self.gif_mut(id) {
            Some(gif) => {
                gif.removed = true;
                Presence::Found
            }
            None => Presence::Missing,
        })
    }
}

impl DepositStore for MemoryStore {
    fn knows_gif(&self, file: &BlobHash) -> Result<bool, StoreError> {
        Ok(self.files.gifs.iter().any(|gif| gif.entry.file == *file))
    }

    fn record_blob(&mut self, hash: &BlobHash, size: u64) -> Result<(), StoreError> {
        self.files.blobs.entry(hash.clone()).or_insert(size);
        Ok(())
    }
}

//! Thumbnails loaded for the displayed thread (F240, F244): their encoded
//! bytes, as the server sent them. The thread says which pictures are
//! near its visible zone; those not yet asked for are fetched, once. The
//! bytes of the pictures still shown are always kept, the others within
//! a budget, the oldest leaving first; another thread forgets everything.
//! A thumbnail that could not be fetched is not asked for again before
//! the next session (nothing is retried with a token the server refused).

use std::collections::HashMap;
use std::sync::Arc;

use disvoice_protocol::{ChannelId, FileId};

use crate::servers::ServerId;

/// Bytes of thumbnails kept beyond those shown.
const BUDGET: usize = 8 * 1024 * 1024;

/// Thread the thumbnails belong to.
pub(crate) type Place = (ServerId, ChannelId);

/// Where a thumbnail stands.
#[derive(Debug, Clone)]
enum Entry {
    /// Asked for, not arrived.
    Asked,
    /// Its bytes, and when the thread last showed it.
    Loaded { bytes: Arc<[u8]>, seen: u64 },
    /// Not fetched: not asked for again before the next session.
    Failed,
}

/// What the thread can draw for a picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Loaded<'a> {
    /// Not asked for yet, or on its way.
    Waiting,
    /// Its encoded bytes.
    Ready(&'a Arc<[u8]>),
    /// Could not be fetched.
    Missing,
}

/// Thumbnails of the displayed thread.
#[derive(Debug, Clone, Default)]
pub(crate) struct Thumbnails {
    place: Option<Place>,
    entries: HashMap<FileId, Entry>,
    /// Pictures near the visible zone, as the thread last said, kept while
    /// the thread is reloaded (reset, new session) or changes.
    near: Vec<FileId>,
    /// Those of them in the loaded messages.
    shown: Vec<FileId>,
    clock: u64,
}

impl Thumbnails {
    /// The thread of `place` says which pictures are near its visible
    /// zone; [`Thumbnails::refresh`] fetches those it holds.
    pub(crate) fn near(&mut self, place: Place, near: &[FileId]) {
        let _ = self.follow(Some(place));
        self.near = near.to_vec();
    }

    /// The pictures near the visible zone that are in the loaded messages
    /// (`present`) and never asked for: to fetch. Called after every
    /// change, so a reloaded thread asks again for what it shows.
    pub(crate) fn refresh(
        &mut self,
        place: Place,
        present: impl Fn(FileId) -> bool,
    ) -> Vec<FileId> {
        if self.place != Some(place) {
            return Vec::new();
        }
        let shown: Vec<FileId> = self
            .near
            .iter()
            .copied()
            .filter(|file| present(*file))
            .collect();
        self.show(place, &shown)
    }

    /// The thread of `place` shows these pictures: those never asked for
    /// are returned, to fetch, in the order given.
    pub(crate) fn show(&mut self, place: Place, shown: &[FileId]) -> Vec<FileId> {
        // A change of thread is settled by the model, its fetches cancelled.
        let _ = self.follow(Some(place));
        self.clock += 1;
        self.shown = shown.to_vec();
        let mut fetch = Vec::new();
        for file in shown {
            match self.entries.get_mut(file) {
                Some(Entry::Loaded { seen, .. }) => *seen = self.clock,
                Some(Entry::Asked | Entry::Failed) => {}
                None => {
                    self.entries.insert(*file, Entry::Asked);
                    fetch.push(*file);
                }
            }
        }
        self.trim();
        fetch
    }

    /// The bytes of a thumbnail arrived; dropped if it is no longer
    /// awaited (another thread, a removed file).
    pub(crate) fn arrived(&mut self, place: Place, file: FileId, bytes: Arc<[u8]>) {
        if self.place != Some(place) {
            return;
        }
        if let Some(entry @ Entry::Asked) = self.entries.get_mut(&file) {
            *entry = Entry::Loaded {
                bytes,
                seen: self.clock,
            };
            self.trim();
        }
    }

    /// A thumbnail could not be fetched.
    pub(crate) fn failed(&mut self, place: Place, file: FileId) {
        if self.place != Some(place) {
            return;
        }
        if let Some(entry @ Entry::Asked) = self.entries.get_mut(&file) {
            *entry = Entry::Failed;
        }
    }

    /// What the thread can draw for `file`.
    pub(crate) fn get(&self, file: FileId) -> Loaded<'_> {
        match self.entries.get(&file) {
            None | Some(Entry::Asked) => Loaded::Waiting,
            Some(Entry::Loaded { bytes, .. }) => Loaded::Ready(bytes),
            Some(Entry::Failed) => Loaded::Missing,
        }
    }

    /// The displayed thread is `place` (or none): the thumbnails of
    /// another one are forgotten. Returns those still on their way, whose
    /// fetch is no longer wanted.
    pub(crate) fn follow(&mut self, place: Option<Place>) -> Vec<FileId> {
        if self.place == place {
            return Vec::new();
        }
        self.place = place;
        // `near` stays: the view tells it again only when what it draws
        // changes, and `refresh` keeps those of the new thread only.
        self.shown.clear();
        self.entries
            .drain()
            .filter(|(_, entry)| matches!(entry, Entry::Asked))
            .map(|(file, _)| file)
            .collect()
    }

    /// Nothing asked for nor kept.
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Keeps only the files still in the loaded messages (one removed by
    /// an edit, a cleanup or a reset leaves; it comes back with its
    /// message). Returns those that were on their way, to cancel.
    pub(crate) fn retain(&mut self, present: impl Fn(FileId) -> bool) -> Vec<FileId> {
        let mut gone = Vec::new();
        self.entries.retain(|file, entry| {
            let kept = present(*file);
            if !kept && matches!(entry, Entry::Asked) {
                gone.push(*file);
            }
            kept
        });
        self.shown.retain(|file| present(*file));
        gone
    }

    /// New session on `server`: the thumbnails that failed may be asked
    /// for again, by the next [`Thumbnails::refresh`].
    pub(crate) fn renewed(&mut self, server: ServerId) {
        if self.place.is_some_and(|(at, _)| at == server) {
            self.entries
                .retain(|_, entry| !matches!(entry, Entry::Failed));
        }
    }

    /// Pictures near the visible zone, as the thread last said (possibly
    /// of a former thread: check they are in the loaded messages).
    pub(crate) fn near_files(&self) -> &[FileId] {
        &self.near
    }

    /// Thread these thumbnails belong to.
    pub(crate) fn place(&self) -> Option<Place> {
        self.place
    }

    /// Bytes of the kept thumbnails.
    pub(crate) fn kept_bytes(&self) -> usize {
        self.entries
            .values()
            .map(|entry| match entry {
                Entry::Loaded { bytes, .. } => bytes.len(),
                Entry::Asked | Entry::Failed => 0,
            })
            .sum()
    }

    /// Beyond the budget, the oldest thumbnails not shown leave.
    fn trim(&mut self) {
        let mut spare: Vec<(u64, FileId, usize)> = self
            .entries
            .iter()
            .filter(|(file, _)| !self.shown.contains(file))
            .filter_map(|(file, entry)| match entry {
                Entry::Loaded { bytes, seen } => Some((*seen, *file, bytes.len())),
                Entry::Asked | Entry::Failed => None,
            })
            .collect();
        let mut total = self.kept_bytes();
        spare.sort_unstable_by_key(|(seen, file, _)| (*seen, *file));
        for (_, file, bytes) in spare {
            if total <= BUDGET {
                break;
            }
            self.entries.remove(&file);
            total -= bytes;
        }
    }
}

#[cfg(test)]
#[path = "thumbnails_tests.rs"]
mod tests;

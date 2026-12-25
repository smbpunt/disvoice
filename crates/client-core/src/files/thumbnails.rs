//! Thumbnails loaded for the displayed thread (F240, F244), those of its
//! attached images and of its link previews (F384 to F386): their encoded
//! bytes, as the server sent them. The thread says which pictures are
//! near its visible zone; those not yet asked for are fetched, once. The
//! bytes of the pictures still shown are always kept, the others within
//! a budget, the oldest leaving first; another thread forgets everything.
//! A thumbnail that could not be fetched is not asked for again before
//! the next session (nothing is retried with a token the server refused).

use std::collections::HashMap;
use std::sync::Arc;

use disvoice_protocol::ChannelId;

use super::picture_id::PictureId;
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
    entries: HashMap<PictureId, Entry>,
    /// Pictures near the visible zone, as the thread last said, kept while
    /// the thread is reloaded (reset, new session) or changes.
    near: Vec<PictureId>,
    /// Those of them in the loaded messages.
    shown: Vec<PictureId>,
    clock: u64,
}

impl Thumbnails {
    /// The thread of `place` says which pictures are near its visible
    /// zone; [`Thumbnails::refresh`] fetches those it holds.
    pub(crate) fn near(&mut self, place: Place, near: &[PictureId]) {
        let _ = self.follow(Some(place));
        self.near = near.to_vec();
    }

    /// The pictures near the visible zone that are in the loaded messages
    /// and shown (`present`: a hidden preview is not) and never asked
    /// for: to fetch. Called after every change, so a reloaded thread asks
    /// again for what it shows.
    pub(crate) fn refresh(
        &mut self,
        place: Place,
        present: impl Fn(&PictureId) -> bool,
    ) -> Vec<PictureId> {
        if self.place != Some(place) {
            return Vec::new();
        }
        let shown: Vec<PictureId> = self
            .near
            .iter()
            .filter(|picture| present(picture))
            .cloned()
            .collect();
        self.show(place, &shown)
    }

    /// The thread of `place` shows these pictures: those never asked for
    /// are returned, to fetch, in the order given.
    pub(crate) fn show(&mut self, place: Place, shown: &[PictureId]) -> Vec<PictureId> {
        // A change of thread is settled by the model, its fetches cancelled.
        let _ = self.follow(Some(place));
        self.clock += 1;
        self.shown = shown.to_vec();
        let mut fetch = Vec::new();
        for picture in shown {
            match self.entries.get_mut(picture) {
                Some(Entry::Loaded { seen, .. }) => *seen = self.clock,
                Some(Entry::Asked | Entry::Failed) => {}
                None => {
                    self.entries.insert(picture.clone(), Entry::Asked);
                    fetch.push(picture.clone());
                }
            }
        }
        self.trim();
        fetch
    }

    /// The bytes of a thumbnail arrived; dropped if it is no longer
    /// awaited (another thread, a removed file).
    pub(crate) fn arrived(&mut self, place: Place, picture: &PictureId, bytes: Arc<[u8]>) {
        if self.place != Some(place) {
            return;
        }
        if let Some(entry @ Entry::Asked) = self.entries.get_mut(picture) {
            *entry = Entry::Loaded {
                bytes,
                seen: self.clock,
            };
            self.trim();
        }
    }

    /// A thumbnail could not be fetched.
    pub(crate) fn failed(&mut self, place: Place, picture: &PictureId) {
        if self.place != Some(place) {
            return;
        }
        if let Some(entry @ Entry::Asked) = self.entries.get_mut(picture) {
            *entry = Entry::Failed;
        }
    }

    /// What the thread can draw for `picture`.
    pub(crate) fn get(&self, picture: &PictureId) -> Loaded<'_> {
        match self.entries.get(picture) {
            None | Some(Entry::Asked) => Loaded::Waiting,
            Some(Entry::Loaded { bytes, .. }) => Loaded::Ready(bytes),
            Some(Entry::Failed) => Loaded::Missing,
        }
    }

    /// The displayed thread is `place` (or none): the thumbnails of
    /// another one are forgotten. Returns those still on their way, whose
    /// fetch is no longer wanted.
    pub(crate) fn follow(&mut self, place: Option<Place>) -> Vec<PictureId> {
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
            .map(|(picture, _)| picture)
            .collect()
    }

    /// Nothing asked for nor kept.
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Nothing kept, and the thread drew no picture.
    pub(crate) fn is_idle(&self) -> bool {
        self.entries.is_empty() && self.near.is_empty()
    }

    /// Keeps only the pictures still in the loaded messages and shown (one
    /// removed by an edit, a cleanup or a reset leaves, and so does a
    /// preview hidden; it comes back with its message). Returns those that
    /// were on their way, to cancel.
    pub(crate) fn retain(&mut self, present: impl Fn(&PictureId) -> bool) -> Vec<PictureId> {
        let mut gone = Vec::new();
        self.entries.retain(|picture, entry| {
            let kept = present(picture);
            if !kept && matches!(entry, Entry::Asked) {
                gone.push(picture.clone());
            }
            kept
        });
        self.shown.retain(|picture| present(picture));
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
    pub(crate) fn near_files(&self) -> &[PictureId] {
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
        let mut spare: Vec<(u64, PictureId, usize)> = self
            .entries
            .iter()
            .filter(|(picture, _)| !self.shown.contains(picture))
            .filter_map(|(picture, entry)| match entry {
                Entry::Loaded { bytes, seen } => Some((*seen, picture.clone(), bytes.len())),
                Entry::Asked | Entry::Failed => None,
            })
            .collect();
        let mut total = self.kept_bytes();
        spare.sort_unstable_by(|(seen, picture, _), (other, beside, _)| {
            (seen, picture).cmp(&(other, beside))
        });
        for (_, picture, bytes) in spare {
            if total <= BUDGET {
                break;
            }
            self.entries.remove(&picture);
            total -= bytes;
        }
    }
}

#[cfg(test)]
#[path = "thumbnails_tests.rs"]
mod tests;

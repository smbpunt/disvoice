//! The entries that wait in a queue, in the order they will play. Whatever
//! touches them goes through here, and leaves the difference to tell
//! ([`Changes`]): none can be forgotten. Pure logic, for `model`.

use std::collections::VecDeque;

use disvoice_protocol::{MessageId, Nickname, PlaybackEntryId, PlaybackQueue, UserId};

use super::changes::Changes;
use super::entry::Entry;

/// Entries that wait, and what happened to them since it was last taken.
#[derive(Debug, Default)]
pub(super) struct Waiting {
    entries: VecDeque<Entry>,
    changes: Changes,
}

impl Waiting {
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    /// In order.
    pub(super) fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }

    /// Adds an entry at the end.
    pub(super) fn push(&mut self, entry: Entry) {
        self.changes.added(entry.shown.clone());
        self.entries.push_back(entry);
    }

    /// Takes the first one, whose turn has come.
    pub(super) fn pop(&mut self) -> Option<Entry> {
        let entry = self.entries.pop_front()?;
        self.changes.removed(entry.shown.entry_id);
        Some(entry)
    }

    /// Removes those that `gone` names; `false`: there was none.
    pub(super) fn remove(&mut self, gone: impl Fn(&Entry) -> bool) -> bool {
        let before = self.entries.len();
        let changes = &mut self.changes;
        self.entries.retain(|entry| {
            let gone = gone(entry);
            if gone {
                changes.removed(entry.shown.entry_id);
            }
            !gone
        });
        self.entries.len() != before
    }

    /// Puts an entry right before another one, or at the end (F562). `false`:
    /// nothing moved, because either does not wait here, or because it was
    /// already there.
    pub(super) fn move_before(
        &mut self,
        entry_id: PlaybackEntryId,
        before: Option<PlaybackEntryId>,
    ) -> bool {
        let to = match before {
            Some(neighbour) => self.place_of(neighbour),
            None => Some(self.entries.len()),
        };
        let (Some(from), Some(to)) = (self.place_of(entry_id), to) else {
            return false;
        };
        // Before itself, or before the one that already follows it.
        if to == from || to == from + 1 {
            return false;
        }
        let Some(entry) = self.entries.remove(from) else {
            return false;
        };
        // Its own place becomes free before a neighbour that follows it.
        self.entries
            .insert(if from < to { to - 1 } else { to }, entry);
        self.changes.moved(entry_id, before);
        true
    }

    fn place_of(&self, id: PlaybackEntryId) -> Option<usize> {
        self.iter().position(|entry| entry.shown.entry_id == id)
    }

    /// `user` has a new nickname. It is no difference to tell: everyone learns
    /// it by itself (F280).
    pub(super) fn rename(&mut self, user: UserId, nickname: &Nickname) {
        for entry in &mut self.entries {
            entry.rename(user, nickname);
        }
    }

    /// The note of what was launched with `launch` is this message. Nothing to
    /// tell: only the entry that plays carries it.
    pub(super) fn noted(&mut self, launch: PlaybackEntryId, message: MessageId) {
        for entry in &mut self.entries {
            entry.noted(launch, message);
        }
    }

    /// What happened since the last call.
    pub(super) fn take_changes(&mut self) -> Changes {
        std::mem::take(&mut self.changes)
    }

    /// All of them, as they are told.
    pub(super) fn told(&self) -> PlaybackQueue {
        let entries = self.iter().map(|entry| entry.shown.clone());
        // Bounded by `Queue::add`, and each identifier is given once.
        PlaybackQueue::new(entries.collect()).expect("a queue within its bounds")
    }
}

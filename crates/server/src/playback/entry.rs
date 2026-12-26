//! An entry of a queue, and the current one: who watches it, its pause, what
//! it is ready to do (F534). Pure logic, for `model`.

use std::collections::HashMap;
use std::time::Duration;

use disvoice_protocol::{PlaybackDuration, PlaybackEntry, PlaybackMedia, PlaybackState, UserId};

use super::clock::EntryClock;
use super::notes::NoteOrigin;
use super::reports::Lengths;

/// Entry of a queue.
#[derive(Debug)]
pub(super) struct Entry {
    /// What is told of it.
    pub(super) shown: PlaybackEntry,
    /// Where its note goes, until it leaves (F539).
    pub(super) origin: Option<NoteOrigin>,
}

/// Paused for everyone, or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Hold {
    Running,
    Paused,
}

/// The player of a viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Player {
    /// Shown, but has not played yet.
    Opening,
    /// Has played.
    Played,
}

/// The entry that plays, or would.
#[derive(Debug)]
pub(super) struct Current {
    pub(super) entry: Entry,
    pub(super) clock: EntryClock,
    pub(super) hold: Hold,
    /// Those whose player shows the video (F534).
    pub(super) viewers: HashMap<UserId, Player>,
    pub(super) lengths: Lengths,
}

impl Current {
    /// Becomes the current one: nobody watches it yet.
    pub(super) fn new(entry: Entry, now: Duration) -> Self {
        let state = match entry.shown.media {
            PlaybackMedia::Video => PlaybackState::Waiting,
            PlaybackMedia::Music => PlaybackState::Loading,
        };
        Self {
            clock: EntryClock::starting(state, now),
            hold: Hold::Running,
            viewers: HashMap::new(),
            lengths: Lengths::new(entry.shown.duration_ms),
            entry,
        }
    }

    /// What the entry does when it is not paused.
    pub(super) fn ready(&self) -> PlaybackState {
        match self.entry.shown.media {
            // Its sound is not played yet (T222).
            PlaybackMedia::Music => PlaybackState::Loading,
            PlaybackMedia::Video => {
                if self.viewers.is_empty() {
                    PlaybackState::Waiting
                } else if self.viewers.values().any(|one| *one == Player::Played) {
                    PlaybackState::Playing
                } else {
                    PlaybackState::Loading
                }
            }
        }
    }

    /// Its length, once it is known.
    pub(super) fn length(&self) -> Option<PlaybackDuration> {
        self.entry.shown.duration_ms
    }
}

//! An entry of a queue, and the current one: who watches it, its pause, what
//! it is ready to do (F534). Pure logic, for `model`.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use disvoice_protocol::{
    EntryNote, Nickname, PlaybackDuration, PlaybackEntry, PlaybackMedia, PlaybackNote,
    PlaybackOutcome, PlaybackState, UserId,
};

use super::clock::EntryClock;
use super::notes::NoteOrigin;
use super::reports::{self, Finding, Lengths, Word};

/// Entry of a queue.
#[derive(Debug)]
pub(super) struct Entry {
    /// What is told of it.
    pub(super) shown: PlaybackEntry,
    /// Where its note goes, until it leaves (F539).
    pub(super) origin: Option<NoteOrigin>,
}

impl Entry {
    /// `user` has a new nickname, which the entry carries if it is theirs.
    pub(super) fn rename(&mut self, user: UserId, nickname: &Nickname) {
        let requester = &mut self.shown.requester;
        if requester.user_id == user {
            requester.nickname = nickname.clone();
        }
    }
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
    /// Does not play it (F536).
    Refused(Finding, Word),
}

/// The entry that plays, or would.
#[derive(Debug)]
pub(super) struct Current {
    /// That of its queue.
    pub(super) media: PlaybackMedia,
    pub(super) entry: Entry,
    pub(super) clock: EntryClock,
    pub(super) hold: Hold,
    /// Those whose player shows the video (F534).
    pub(super) viewers: HashMap<UserId, Player>,
    /// Those in the channel whose player played it last time, shown now or
    /// not: a player hidden for a moment does not leave the word to those who
    /// are refused the video (F536).
    pub(super) played: HashSet<UserId>,
    pub(super) lengths: Lengths,
}

impl Current {
    /// Becomes the current one: nobody watches it yet.
    pub(super) fn new(media: PlaybackMedia, entry: Entry, now: Duration) -> Self {
        let state = match media {
            PlaybackMedia::Video => PlaybackState::Waiting,
            PlaybackMedia::Music => PlaybackState::Loading,
        };
        Self {
            media,
            clock: EntryClock::starting(state, now),
            hold: Hold::Running,
            viewers: HashMap::new(),
            played: HashSet::new(),
            lengths: Lengths::new(entry.shown.duration_ms),
            entry,
        }
    }

    /// What the entry does when it is not paused.
    pub(super) fn ready(&self) -> PlaybackState {
        match self.media {
            // Its sound is not played yet (T222).
            PlaybackMedia::Music => PlaybackState::Loading,
            PlaybackMedia::Video => {
                let shows = |player| self.viewers.values().any(|one| *one == player);
                if shows(Player::Played) {
                    PlaybackState::Playing
                } else if shows(Player::Opening) {
                    PlaybackState::Loading
                } else {
                    // Nobody, or only those who are refused it.
                    PlaybackState::Waiting
                }
            }
        }
    }

    /// Is it given up, and why (F536)?
    pub(super) fn given_up(&self) -> Option<Finding> {
        let shown = self.viewers.values().map(|player| match player {
            Player::Opening | Player::Played => None,
            Player::Refused(finding, word) => Some((*finding, *word)),
        });
        reports::given_up(shown.chain(self.played.iter().map(|_| None)))
    }

    /// Its note, if it did not leave it yet (F539).
    pub(super) fn take_note(
        &mut self,
        outcome: PlaybackOutcome,
    ) -> Option<(NoteOrigin, PlaybackNote)> {
        let origin = self.entry.origin.take()?;
        let shown = &self.entry.shown;
        let note = PlaybackNote::Entry(EntryNote {
            media: self.media,
            video_id: shown.video_id.clone(),
            title: shown.title.clone(),
            outcome,
        });
        Some((origin, note))
    }

    /// Its length, once it is known.
    pub(super) fn length(&self) -> Option<PlaybackDuration> {
        self.entry.shown.duration_ms
    }
}

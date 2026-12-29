//! An entry of a queue, and the current one: who watches it, its sound, its
//! pause, what it is ready to do (F534, F544). Pure logic, for `model`.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use disvoice_protocol::{
    EntryNote, MessageId, Nickname, PlaybackDuration, PlaybackEntry, PlaybackEntryId,
    PlaybackMedia, PlaybackNote, PlaybackOutcome, PlaybackState, UserId,
};

use super::clock::EntryClock;
use super::model::Held;
use super::notes::{NoteOrder, NoteOrigin};
use super::reports::{self, Finding, Lengths, Word};

/// Entry of a queue.
#[derive(Debug)]
pub(super) struct Entry {
    /// What is told of it.
    pub(super) shown: PlaybackEntry,
    /// First entry launched with it: itself, or that of its playlist. They all
    /// have the same note (F563).
    pub(super) launch: PlaybackEntryId,
    /// What there still is to write of it in the chat.
    pub(super) trace: Trace,
    /// The message of its note, once written.
    pub(super) note: Option<MessageId>,
}

/// What an entry still has to write in the chat (F539).
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Trace {
    /// Its note, there.
    Due(NoteOrigin),
    /// Its note is left; if it is refused, the note will say so.
    Left,
    /// Nothing: its note is right, or is that of its playlist (F563).
    Settled,
}

impl Entry {
    /// `user` has a new nickname, which the entry carries if it is theirs.
    pub(super) fn rename(&mut self, user: UserId, nickname: &Nickname) {
        let requester = &mut self.shown.requester;
        if requester.user_id == user {
            requester.nickname = nickname.clone();
        }
    }

    /// The note of what was launched with `launch` is this message; is it that
    /// of this entry?
    pub(super) fn noted(&mut self, launch: PlaybackEntryId, message: MessageId) -> bool {
        let its_own = self.launch == launch;
        if its_own {
            self.note = Some(message);
        }
        its_own
    }
}

/// Paused for everyone, or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Hold {
    Running,
    /// By a person.
    Paused,
    /// By nobody: its sound cannot come. Only a piece of music is.
    Held(Held),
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

/// Is the sound of a piece of music heard in the channel?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Heard {
    /// Not yet, or no longer.
    Awaited,
    Flowing,
}

/// Sound of the current entry, as the voice task is ordered to play it; a
/// video has none here.
#[derive(Debug)]
pub(super) struct Sound {
    /// Number of the order: a jump, a pause or a resumption gives another one.
    pub(super) take: u64,
    /// How many times it failed and kept its place.
    pub(super) attempt: u32,
    /// Where it starts.
    pub(super) from: Duration,
    /// When it may be asked of the program.
    pub(super) opens_at: Duration,
    pub(super) heard: Heard,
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
    pub(super) sound: Sound,
}

impl Current {
    /// Becomes the current one: nobody watches or hears it yet. Its sound may
    /// be asked for from `opens_at` on.
    pub(super) fn new(
        media: PlaybackMedia,
        entry: Entry,
        (now, opens_at): (Duration, Duration),
    ) -> Self {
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
            sound: Sound {
                take: 0,
                attempt: 0,
                from: Duration::ZERO,
                opens_at,
                heard: Heard::Awaited,
            },
            entry,
        }
    }

    /// Its sound starts again from where its clock is, as another order.
    pub(super) fn restart(&mut self, now: Duration) {
        self.sound.take += 1;
        self.sound.from = self.clock.position(now);
        self.sound.heard = Heard::Awaited;
    }

    /// What the entry does when it is not paused.
    pub(super) fn ready(&self) -> PlaybackState {
        match self.media {
            PlaybackMedia::Music => match self.sound.heard {
                Heard::Awaited => PlaybackState::Loading,
                Heard::Flowing => PlaybackState::Playing,
            },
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

    /// The note it leaves, once: a video as soon as its turn comes, watched or
    /// not; a piece of music when it really plays (F539).
    pub(super) fn turn_note(&mut self) -> Option<NoteOrder> {
        let after = match self.media {
            PlaybackMedia::Video => Trace::Left,
            PlaybackMedia::Music if self.clock.state() == PlaybackState::Playing => Trace::Settled,
            PlaybackMedia::Music => return None,
        };
        match std::mem::replace(&mut self.entry.trace, Trace::Settled) {
            Trace::Due(origin) => {
                self.entry.trace = after;
                Some(self.leave(origin, PlaybackOutcome::Launched))
            }
            other => {
                self.entry.trace = other;
                None
            }
        }
    }

    /// It is given up: its note says why, the one it already left included
    /// (F536, F539).
    pub(super) fn refusal_note(&mut self, outcome: PlaybackOutcome) -> Option<NoteOrder> {
        match std::mem::replace(&mut self.entry.trace, Trace::Settled) {
            Trace::Due(origin) => Some(self.leave(origin, outcome)),
            Trace::Left => Some(NoteOrder::Correct {
                entry_id: self.entry.shown.entry_id,
                outcome,
            }),
            Trace::Settled => None,
        }
    }

    /// Someone really watched it: whatever happens next, it was not refused.
    pub(super) fn settle_note(&mut self) {
        if self.entry.trace == Trace::Left {
            self.entry.trace = Trace::Settled;
        }
    }

    fn leave(&self, origin: NoteOrigin, outcome: PlaybackOutcome) -> NoteOrder {
        let shown = &self.entry.shown;
        NoteOrder::Leave {
            launch: self.entry.launch,
            origin,
            note: PlaybackNote::Entry(EntryNote {
                media: self.media,
                video_id: shown.video_id.clone(),
                title: shown.title.clone(),
                outcome,
            }),
        }
    }

    /// Its length, once it is known.
    pub(super) fn length(&self) -> Option<PlaybackDuration> {
        self.entry.shown.duration_ms
    }
}

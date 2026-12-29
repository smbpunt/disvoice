//! The music or the videos of one voice channel, pure logic: the current entry,
//! those that wait (F519, F523 to F525), the life of a video (F534, F536:
//! `players`), the sound of the music (F544: `sound`) and what holds it back
//! (F549, F564: `held`).
//! The rights are checked before (`channels`); the time is given by the caller.
//!
//! The state of the clock is never set directly: it follows from the pause
//! asked for and from what is ready to play ([`Queue::settle`]).

use std::time::Duration;

use disvoice_protocol::{
    ErrorCode, MAX_PLAYBACK_QUEUE, MessageId, Nickname, PlaybackAction, PlaybackEntryId,
    PlaybackMedia, PlaybackPosition, PlaybackSpeed, PlaybackState, QueuePlace, UserId,
};

mod held;
mod players;
mod sound;
mod told;

pub(super) use held::Held;

use super::changes::Changes;
use super::entry::{Current, Entry, Hold};
use super::notes::NoteOrder;
use super::reports;
use super::waiting::Waiting;
use crate::music::sound::Supply;
use sound::Opening;

/// Entries of one person in a queue, the current one included (F519).
const MAX_ENTRIES_PER_MEMBER: usize = 100;

/// How long an empty channel keeps what it plays (F525).
const GRACE: Duration = Duration::from_secs(30);

/// How long a piece of music may load before it is given up: a queue is never
/// stuck on one whose sound does not come. Only a safety net, longer than the
/// five minutes after which the program says it itself (`OPEN_LIMIT` of
/// `disvoice-music`): it can wait for its turn behind five downloads.
const MUSIC_LOADING: Duration = Duration::from_secs(5 * 60 + 30);

/// The queue, or the share of the person in it, is full (F519).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("playback queue full")]
pub(crate) struct QueueFull;

/// What a change is worth telling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub(super) enum Outcome {
    /// Nothing.
    Unchanged,
    /// The current entry: its clock or its length.
    Current,
    /// The entries that wait, by the differences that
    /// [`Queue::take_changes`] gives.
    Queue,
    /// Another entry is the current one.
    Next,
    /// Nothing is left to play: the queue is to be dropped.
    Over,
}

/// What plays and what waits, of one kind, in a channel: exists as long as
/// there is a current entry, and knows nothing of the other kind (F521).
#[derive(Debug)]
pub(super) struct Queue {
    current: Current,
    waiting: Waiting,
    /// Since when nobody is in the channel (F525).
    empty_since: Option<Duration>,
    /// Note of an entry just given up (F536, F549), until it is taken.
    given_up: Option<NoteOrder>,
    /// Pieces of music in a row that failed for a reason that is not their own
    /// (F544).
    failures: u32,
}

impl Queue {
    /// Starts a queue of this kind.
    pub(super) fn starting(media: PlaybackMedia, entry: Entry, now: Duration) -> Self {
        Self {
            current: Current::new(media, entry, (now, now)),
            waiting: Waiting::default(),
            empty_since: None,
            given_up: None,
            failures: 0,
        }
    }

    /// Adds an entry at the end, within the bounds of F519.
    pub(super) fn add(&mut self, entry: Entry) -> Result<QueuePlace, QueueFull> {
        let requester = entry.shown.requester.user_id;
        let theirs = |entry: &&Entry| entry.shown.requester.user_id == requester;
        if self.waiting.len() + 1 >= MAX_PLAYBACK_QUEUE
            || self.entries().filter(theirs).count() >= MAX_ENTRIES_PER_MEMBER
        {
            return Err(QueueFull);
        }
        let place = QueuePlace::new(self.waiting.len() as u64 + 1).map_err(|_| QueueFull)?;
        self.waiting.push(entry);
        Ok(place)
    }

    /// Every entry, the current one first.
    pub(super) fn entries(&self) -> impl Iterator<Item = &Entry> {
        std::iter::once(&self.current.entry).chain(self.waiting.iter())
    }

    /// The current entry.
    pub(super) fn current(&self) -> &Entry {
        &self.current.entry
    }

    /// Acts on the current entry (F523), for someone who controls it. The
    /// second of two people who pause, or go on, at the same time changes
    /// nothing, nor does anyone but by a skip while the music is held back;
    /// once it is ready, resuming it asks for its sound again.
    pub(super) fn control(
        &mut self,
        action: PlaybackAction,
        now: Duration,
    ) -> Result<Outcome, ErrorCode> {
        let hold = self.current.hold;
        Ok(match (action, hold) {
            (PlaybackAction::Pause { position_ms }, Hold::Running) => {
                self.current.hold = Hold::Paused;
                self.go_to(position_ms, now)
            }
            (PlaybackAction::Resume { position_ms }, Hold::Paused | Hold::Held(Held::Ready)) => {
                self.current.hold = Hold::Running;
                self.go_to(position_ms, now)
            }
            (
                PlaybackAction::Seek { position_ms },
                Hold::Running | Hold::Paused | Hold::Held(Held::Ready),
            ) => self.go_to(position_ms, now),
            (PlaybackAction::Skip, _) => self.next(now, Opening::Later),
            (PlaybackAction::SetSpeed { speed }, _) => return self.set_speed(speed, now),
            (PlaybackAction::Pause { .. }, Hold::Paused | Hold::Held(_))
            | (PlaybackAction::Resume { .. }, Hold::Running)
            | (
                PlaybackAction::Resume { .. } | PlaybackAction::Seek { .. },
                Hold::Held(Held::Refused { .. } | Held::Lost { .. }),
            )
            // It no longer waits: too late to remove it.
            | (PlaybackAction::Remove, _) => Outcome::Unchanged,
        })
    }

    /// Goes there, or to the next entry from the end on (F523).
    fn go_to(&mut self, position: PlaybackPosition, now: Duration) -> Outcome {
        let position = Duration::from_millis(position.get());
        if reports::is_over(position, self.current.length()) {
            return self.next(now, Opening::Later);
        }
        self.current.clock.go_to(position, now);
        self.current.restart(now);
        self.settle(now);
        Outcome::Current
    }

    /// Music always plays at its own speed (F523).
    fn set_speed(&mut self, speed: PlaybackSpeed, now: Duration) -> Result<Outcome, ErrorCode> {
        match self.current.media {
            PlaybackMedia::Music => Err(ErrorCode::InvalidState),
            PlaybackMedia::Video => Ok(changed(
                self.current.clock.set_speed(speed, now),
                Outcome::Current,
            )),
        }
    }

    /// The next entry becomes the current one. Nobody watches it yet: each
    /// player says so again. `opening`: when its sound may be asked for.
    fn next(&mut self, now: Duration, opening: Opening) -> Outcome {
        let Some(entry) = self.waiting.pop() else {
            return Outcome::Over;
        };
        self.current = Current::new(self.current.media, entry, (now, opening.at(now)));
        self.settle(now);
        Outcome::Next
    }

    /// Removes the entries that wait and that `gone` names.
    pub(super) fn remove_waiting(&mut self, gone: impl Fn(&Entry) -> bool) -> Outcome {
        changed(self.waiting.remove(gone), Outcome::Queue)
    }

    /// Makes an entry that waits play right before another one, or last
    /// (F562); one that does not wait here moves nothing.
    pub(super) fn move_before(
        &mut self,
        entry_id: PlaybackEntryId,
        before: Option<PlaybackEntryId>,
    ) -> Outcome {
        changed(self.waiting.move_before(entry_id, before), Outcome::Queue)
    }

    /// What happened to the entries that wait since the last call.
    pub(super) fn take_changes(&mut self) -> Changes {
        self.waiting.take_changes()
    }

    /// Removes every entry that `gone` names, the current one included.
    pub(super) fn remove(&mut self, gone: impl Fn(&Entry) -> bool, now: Duration) -> Outcome {
        let removed = self.remove_waiting(&gone);
        if gone(self.current()) {
            self.next(now, Opening::Later)
        } else {
            removed
        }
    }

    /// The last person left the channel: what plays waits for a return, for
    /// a while (F525).
    pub(super) fn emptied(&mut self, now: Duration) -> Outcome {
        self.empty_since = Some(now);
        let changed = self.settle(now);
        self.current.restart(now);
        self::changed(changed, Outcome::Current)
    }

    /// Someone is in the channel.
    pub(super) fn joined(&mut self, now: Duration) -> Outcome {
        if self.empty_since.take().is_some() {
            self.current.restart(now);
        }
        changed(self.settle(now), Outcome::Current)
    }

    /// Puts the clock in the state that follows from everything else; `true`
    /// if it changed.
    fn settle(&mut self, now: Duration) -> bool {
        let state = match (self.current.hold, self.empty_since) {
            (Hold::Paused | Hold::Held(_), _) => PlaybackState::Paused,
            (Hold::Running, Some(_)) => PlaybackState::Waiting,
            (Hold::Running, None) => self.current.ready(),
        };
        self.current.clock.enter(state, now)
    }

    /// When something happens by itself: the end of a video, that of the
    /// patience for a piece of music that loads, or that of the grace of an
    /// empty channel, where nothing plays. The end of a piece of music is the
    /// one of its sound, that the voice task tells.
    pub(super) fn deadline(&self) -> Option<Duration> {
        match self.empty_since {
            Some(since) => Some(since + GRACE),
            None if self.sound_awaited() => Some(self.current.clock.entered() + MUSIC_LOADING),
            None => match self.current.media {
                PlaybackMedia::Music => None,
                PlaybackMedia::Video => {
                    let end = Duration::from_millis(self.current.length()?.get());
                    self.current.clock.reaches(end)
                }
            },
        }
    }

    /// The deadline is reached: `at` is its time, not that of the wake-up,
    /// which can be late. `supply`: what the music program gives then.
    pub(super) fn expire(&mut self, at: Duration, supply: Supply) -> Outcome {
        match self.empty_since {
            Some(_) => Outcome::Over,
            None if self.sound_awaited() => self.fail_again(at, supply),
            None => self.next(at, Opening::AtOnce),
        }
    }

    /// What there is to write in the chat since the last call, in order: of an
    /// entry just given up, then of the one whose turn came (F539).
    pub(super) fn take_notes(&mut self) -> impl Iterator<Item = NoteOrder> {
        let given_up = self.given_up.take();
        given_up.into_iter().chain(self.current.turn_note())
    }

    /// The note of what was launched with the entry `launch` is this message
    /// (F563): their entries carry it from now on. `true`: so does the current
    /// one, which is to be told.
    pub(super) fn noted(&mut self, launch: PlaybackEntryId, message: MessageId) -> bool {
        self.waiting.noted(launch, message);
        self.current.entry.noted(launch, message)
    }

    /// `user` has a new nickname: their entries carry it from now on.
    pub(super) fn rename(&mut self, user: UserId, nickname: &Nickname) {
        self.current.entry.rename(user, nickname);
        self.waiting.rename(user, nickname);
    }

    /// Is this the current entry?
    pub(super) fn is_current(&self, id: PlaybackEntryId) -> bool {
        self.current().shown.entry_id == id
    }
}

fn changed(changed: bool, outcome: Outcome) -> Outcome {
    if changed { outcome } else { Outcome::Unchanged }
}

#[cfg(test)]
mod tests;

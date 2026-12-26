//! What one voice channel plays, pure logic: the current entry, those that
//! wait, the common volume (F519, F523 to F526), and the life of a video
//! (F534, F536). The rights are checked before (`channels`); the time is given by
//! the caller.
//!
//! The state of the clock is never set directly: it follows from the pause
//! asked for and from what is ready to play ([`ChannelQueue::settle`]).

use std::collections::VecDeque;
use std::time::Duration;

use disvoice_protocol::{
    CurrentPlayback, ErrorCode, MAX_PLAYBACK_QUEUE, Nickname, PlaybackAction, PlaybackDuration,
    PlaybackEntry, PlaybackEntryId, PlaybackMedia, PlaybackNote, PlaybackOutcome, PlaybackPosition,
    PlaybackQueue, PlaybackSpeed, PlaybackState, PlaybackVolume, QueuePlace, UserId,
};

use super::entry::{Current, Entry, Hold, Player};
use super::notes::NoteOrigin;
use super::reports::{self, Finding, Word};

/// Entries of one person in a channel, the current one included (F519).
const MAX_ENTRIES_PER_MEMBER: usize = 25;

/// How long an empty channel keeps what it plays (F525).
const GRACE: Duration = Duration::from_secs(30);

/// How long a piece of music may load before it is given up: a queue is never
/// stuck on one whose sound does not come.
const MUSIC_LOADING: Duration = Duration::from_secs(30);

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
    /// The volume, or the entries that wait.
    Queue,
    /// Another entry is the current one.
    Next,
    /// Nothing is left to play: the queue is to be dropped, and its volume
    /// with it (F526).
    Over,
}

/// What a channel plays and what waits there: exists as long as there is a
/// current entry.
#[derive(Debug)]
pub(super) struct ChannelQueue {
    current: Current,
    waiting: VecDeque<Entry>,
    volume: PlaybackVolume,
    /// Since when nobody is in the channel (F525).
    empty_since: Option<Duration>,
    /// Note of an entry just given up (F536, F549), until it is taken.
    given_up: Option<(NoteOrigin, PlaybackNote)>,
}

impl ChannelQueue {
    /// Starts a queue, at full volume (F526).
    pub(super) fn starting(entry: Entry, now: Duration) -> Self {
        Self {
            current: Current::new(entry, now),
            waiting: VecDeque::new(),
            volume: PlaybackVolume::default(),
            empty_since: None,
            given_up: None,
        }
    }

    /// Adds an entry at the end, within the bounds of F519.
    pub(super) fn add(&mut self, entry: Entry) -> Result<QueuePlace, QueueFull> {
        let requester = entry.shown.requester.user_id;
        let theirs = |entry: &&PlaybackEntry| entry.requester.user_id == requester;
        if self.waiting.len() + 1 >= MAX_PLAYBACK_QUEUE
            || self.entries().filter(theirs).count() >= MAX_ENTRIES_PER_MEMBER
        {
            return Err(QueueFull);
        }
        let place = QueuePlace::new(self.waiting.len() as u64 + 1).map_err(|_| QueueFull)?;
        self.waiting.push_back(entry);
        Ok(place)
    }

    /// Every entry, the current one first.
    pub(super) fn entries(&self) -> impl Iterator<Item = &PlaybackEntry> {
        std::iter::once(&self.current.entry)
            .chain(&self.waiting)
            .map(|entry| &entry.shown)
    }

    /// The current entry.
    pub(super) fn current(&self) -> &PlaybackEntry {
        &self.current.entry.shown
    }

    /// Acts on the current entry (F523), for someone who controls it. The
    /// second of two people who pause, or go on, at the same time changes
    /// nothing.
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
            (PlaybackAction::Resume { position_ms }, Hold::Paused) => {
                self.current.hold = Hold::Running;
                self.go_to(position_ms, now)
            }
            (PlaybackAction::Seek { position_ms }, _) => self.go_to(position_ms, now),
            (PlaybackAction::Skip, _) => self.next(now),
            (PlaybackAction::SetSpeed { speed }, _) => return self.set_speed(speed, now),
            (PlaybackAction::Pause { .. }, Hold::Paused)
            | (PlaybackAction::Resume { .. }, Hold::Running)
            // It no longer waits: too late to remove it.
            | (PlaybackAction::Remove, _) => Outcome::Unchanged,
        })
    }

    /// Goes there, or to the next entry from the end on (F523).
    fn go_to(&mut self, position: PlaybackPosition, now: Duration) -> Outcome {
        let position = Duration::from_millis(position.get());
        if reports::is_over(position, self.current.length()) {
            return self.next(now);
        }
        self.current.clock.go_to(position, now);
        self.settle(now);
        Outcome::Current
    }

    /// Music always plays at its own speed (F523).
    fn set_speed(&mut self, speed: PlaybackSpeed, now: Duration) -> Result<Outcome, ErrorCode> {
        match self.current().media {
            PlaybackMedia::Music => Err(ErrorCode::InvalidState),
            PlaybackMedia::Video => Ok(changed(
                self.current.clock.set_speed(speed, now),
                Outcome::Current,
            )),
        }
    }

    /// Sets the common volume (F526).
    pub(super) fn set_volume(&mut self, volume: PlaybackVolume) -> Outcome {
        changed(
            std::mem::replace(&mut self.volume, volume) != volume,
            Outcome::Queue,
        )
    }

    /// The next entry becomes the current one. Nobody watches it yet: each
    /// player says so again.
    fn next(&mut self, now: Duration) -> Outcome {
        let Some(entry) = self.waiting.pop_front() else {
            return Outcome::Over;
        };
        self.current = Current::new(entry, now);
        self.settle(now);
        Outcome::Next
    }

    /// Removes the entries that wait and that `gone` names.
    pub(super) fn remove_waiting(&mut self, gone: impl Fn(&PlaybackEntry) -> bool) -> Outcome {
        let before = self.waiting.len();
        self.waiting.retain(|entry| !gone(&entry.shown));
        changed(self.waiting.len() != before, Outcome::Queue)
    }

    /// Removes every entry that `gone` names, the current one included.
    pub(super) fn remove(
        &mut self,
        gone: impl Fn(&PlaybackEntry) -> bool,
        now: Duration,
    ) -> Outcome {
        let removed = self.remove_waiting(&gone);
        if gone(self.current()) {
            self.next(now)
        } else {
            removed
        }
    }

    /// The player of `user` shows the current entry (F534). Said twice, it
    /// changes nothing. Music has no player.
    pub(super) fn watch(&mut self, user: UserId, now: Duration) -> Result<Outcome, ErrorCode> {
        match self.current().media {
            PlaybackMedia::Music => Err(ErrorCode::InvalidState),
            PlaybackMedia::Video => {
                let viewers = &mut self.current.viewers;
                viewers.entry(user).or_insert(Player::Opening);
                Ok(changed(self.settle(now), Outcome::Current))
            }
        }
    }

    /// `user` left the channel, and what they watched with it.
    pub(super) fn departed(&mut self, user: UserId, now: Duration) -> Outcome {
        self.current.played.remove(&user);
        self.current.viewers.remove(&user);
        self.weigh(now)
    }

    /// The player of `user` is removed: those who are left may be all of them
    /// to refuse the video (F536).
    pub(super) fn unwatch(&mut self, user: UserId, now: Duration) -> Outcome {
        match self.current.viewers.remove(&user) {
            Some(_) => self.weigh(now),
            None => Outcome::Unchanged,
        }
    }

    /// The player of `user` does not play the video (F536); `invalid_state` if
    /// they do not watch.
    pub(super) fn refused(
        &mut self,
        user: UserId,
        (finding, word): (Finding, Word),
        now: Duration,
    ) -> Result<Outcome, ErrorCode> {
        let player = self.current.viewers.get_mut(&user);
        *player.ok_or(ErrorCode::InvalidState)? = Player::Refused(finding, word);
        self.current.played.remove(&user);
        Ok(self.weigh(now))
    }

    /// Goes on to the next entry if the viewers give this one up (F536).
    fn weigh(&mut self, now: Duration) -> Outcome {
        match self.current.given_up() {
            Some(finding) => {
                self.given_up = self.current.take_note(finding.into());
                self.next(now)
            }
            None => changed(self.settle(now), Outcome::Current),
        }
    }

    /// The player of `user` plays, at this position, a video of this length;
    /// `invalid_state` if they do not watch.
    pub(super) fn plays(
        &mut self,
        user: UserId,
        (length, position): (PlaybackDuration, PlaybackPosition),
        now: Duration,
    ) -> Result<Outcome, ErrorCode> {
        let current = &mut self.current;
        let player = current.viewers.get_mut(&user);
        *player.ok_or(ErrorCode::InvalidState)? = Player::Played;
        current.played.insert(user);
        current.lengths.tell(user, length);
        let agreed = current.lengths.agreed();
        let corrected = std::mem::replace(&mut current.entry.shown.duration_ms, agreed) != agreed;
        if current.clock.state() == PlaybackState::Loading {
            let held = current.clock.position(now);
            current.clock.go_to(reports::start(held, position), now);
        }
        // Already over at this length, its deadline is passed: the task goes
        // on to the next one by itself.
        let started = self.settle(now);
        Ok(changed(started || corrected, Outcome::Current))
    }

    /// The last person left the channel: what plays waits for a return, for
    /// a while (F525).
    pub(super) fn emptied(&mut self, now: Duration) -> Outcome {
        self.empty_since = Some(now);
        changed(self.settle(now), Outcome::Current)
    }

    /// Someone is in the channel.
    pub(super) fn joined(&mut self, now: Duration) -> Outcome {
        self.empty_since = None;
        changed(self.settle(now), Outcome::Current)
    }

    /// Puts the clock in the state that follows from everything else; `true`
    /// if it changed.
    fn settle(&mut self, now: Duration) -> bool {
        let state = match (self.current.hold, self.empty_since) {
            (Hold::Paused, _) => PlaybackState::Paused,
            (Hold::Running, Some(_)) => PlaybackState::Waiting,
            (Hold::Running, None) => self.current.ready(),
        };
        self.current.clock.enter(state, now)
    }

    /// When something happens by itself: the end of the current entry, that of
    /// the patience for a piece of music that loads, or that of the grace of
    /// an empty channel, where nothing plays.
    pub(super) fn deadline(&self) -> Option<Duration> {
        match self.empty_since {
            Some(since) => Some(since + GRACE),
            None if self.sound_awaited() => Some(self.current.clock.entered() + MUSIC_LOADING),
            None => {
                let end = Duration::from_millis(self.current.length()?.get());
                self.current.clock.reaches(end)
            }
        }
    }

    /// Is the current entry a piece of music that loads?
    fn sound_awaited(&self) -> bool {
        match self.current().media {
            PlaybackMedia::Music => self.current.clock.state() == PlaybackState::Loading,
            PlaybackMedia::Video => false,
        }
    }

    /// The deadline is reached: `at` is its time, not that of the wake-up,
    /// which can be late.
    pub(super) fn expire(&mut self, at: Duration) -> Outcome {
        match self.empty_since {
            Some(_) => Outcome::Over,
            None => {
                if self.sound_awaited() {
                    self.given_up = self.current.take_note(PlaybackOutcome::Failed);
                }
                self.next(at)
            }
        }
    }

    /// The note that an entry leaves, once: as soon as it plays (F539), or
    /// when it is given up (F536, F549). The one that follows an entry given up has
    /// no viewer yet: it does not play in the same change.
    pub(super) fn take_note(&mut self) -> Option<(NoteOrigin, PlaybackNote)> {
        self.given_up.take().or_else(|| {
            let plays = self.current.clock.state() == PlaybackState::Playing;
            plays.then(|| self.current.take_note(PlaybackOutcome::Played))?
        })
    }

    /// `user` has a new nickname: their entries carry it from now on.
    pub(super) fn rename(&mut self, user: UserId, nickname: &Nickname) {
        let entries = std::iter::once(&mut self.current.entry).chain(&mut self.waiting);
        for entry in entries {
            let requester = &mut entry.shown.requester;
            if requester.user_id == user {
                requester.nickname = nickname.clone();
            }
        }
    }

    /// The current entry as it is told at `now`.
    pub(super) fn told(&self, now: Duration) -> CurrentPlayback {
        CurrentPlayback {
            entry: self.current().clone(),
            clock: self.current.clock.told(now),
        }
    }

    /// The common volume and the entries that wait, as they are told.
    pub(super) fn told_queue(&self) -> (PlaybackVolume, PlaybackQueue) {
        let waiting = self.waiting.iter().map(|entry| entry.shown.clone());
        let entries = PlaybackQueue::new(waiting.collect());
        // Bounded by `add`, and each identifier is given once.
        (self.volume, entries.expect("a queue within its bounds"))
    }

    /// Is this the current entry?
    pub(super) fn is_current(&self, id: PlaybackEntryId) -> bool {
        self.current().entry_id == id
    }
}

fn changed(changed: bool, outcome: Outcome) -> Outcome {
    if changed { outcome } else { Outcome::Unchanged }
}

#[cfg(test)]
mod tests;

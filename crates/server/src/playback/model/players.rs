//! What the players of the viewers say of the current video (F534, F536).

use std::time::Duration;

use disvoice_protocol::{
    ErrorCode, PlaybackDuration, PlaybackMedia, PlaybackPosition, PlaybackState, UserId,
};

use super::sound::Opening;
use super::{Outcome, Queue, changed};
use crate::playback::entry::Player;
use crate::playback::reports::{self, Finding, Word};

impl Queue {
    /// The player of `user` shows the current entry (F534). Said twice, it
    /// changes nothing. Music has no player.
    pub(in crate::playback) fn watch(
        &mut self,
        user: UserId,
        now: Duration,
    ) -> Result<Outcome, ErrorCode> {
        match self.current.media {
            PlaybackMedia::Music => Err(ErrorCode::InvalidState),
            PlaybackMedia::Video => {
                let viewers = &mut self.current.viewers;
                viewers.entry(user).or_insert(Player::Opening);
                Ok(changed(self.settle(now), Outcome::Current))
            }
        }
    }

    /// `user` left the channel, and what they watched with it.
    pub(in crate::playback) fn departed(&mut self, user: UserId, now: Duration) -> Outcome {
        self.current.played.remove(&user);
        self.current.viewers.remove(&user);
        self.weigh(now)
    }

    /// The player of `user` is removed: those who are left may be all of them
    /// to refuse the video (F536).
    pub(in crate::playback) fn unwatch(&mut self, user: UserId, now: Duration) -> Outcome {
        match self.current.viewers.remove(&user) {
            Some(_) => self.weigh(now),
            None => Outcome::Unchanged,
        }
    }

    /// The player of `user` does not play the video (F536); `invalid_state` if
    /// they do not watch.
    pub(in crate::playback) fn refused(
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
                self.given_up = self.current.refusal_note(finding.into());
                self.next(now, Opening::Later)
            }
            None => changed(self.settle(now), Outcome::Current),
        }
    }

    /// The player of `user` plays, at this position, a video of this length;
    /// `invalid_state` if they do not watch.
    pub(in crate::playback) fn plays(
        &mut self,
        user: UserId,
        (length, position): (PlaybackDuration, PlaybackPosition),
        now: Duration,
    ) -> Result<Outcome, ErrorCode> {
        let current = &mut self.current;
        let player = current.viewers.get_mut(&user);
        *player.ok_or(ErrorCode::InvalidState)? = Player::Played;
        current.played.insert(user);
        current.settle_note();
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
}

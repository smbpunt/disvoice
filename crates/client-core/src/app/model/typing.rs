//! "Typing…" (F327, F286 extended): who writes in my conversations, shown
//! 6 s after their last signal or until their message, and my own
//! signals, one every 3 s at most while the draft changes, none while I am
//! Invisible out of voice. Pure rules on the times given by the model's
//! clock, then the model's side.

use std::time::{Duration, Instant};

use disvoice_protocol::{
    ChannelId, ClientMessage, ConversationState, DirectRequest, Status, TYPING_INTERVAL_SECS,
    TYPING_TTL_SECS, UserId,
};

use super::super::command::{Command, Purpose};
use super::super::states::ServerStates;
use super::AppModel;
use crate::servers::ServerId;
use crate::state::PlaceInfo;

/// How long a signal received stays shown.
const SHOWN_FOR: Duration = Duration::from_secs(TYPING_TTL_SECS);

/// Least time between two signals of mine in the same place.
const SENT_EVERY: Duration = Duration::from_secs(TYPING_INTERVAL_SECS);

/// A place of chat of a server.
type At = (ServerId, ChannelId);

/// Who writes where, and when I last said that I write.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Typing {
    /// Signals received, the oldest writer first.
    writers: Vec<(At, UserId, Instant)>,
    /// My last signal in each place.
    sent: Vec<(At, Instant)>,
}

impl Typing {
    /// `user` writes in `place`: shown again for 6 s, at the place they
    /// already had in the order.
    pub(crate) fn received(&mut self, place: At, user: UserId, now: Instant) {
        match self
            .writers
            .iter_mut()
            .find(|(at, writer, _)| *at == place && *writer == user)
        {
            Some(known) => known.2 = now,
            None => self.writers.push((place, user, now)),
        }
    }

    /// A message of `user` arrived in `place`: they no longer write.
    pub(crate) fn sent_message(&mut self, place: At, user: UserId) {
        self.writers
            .retain(|(at, writer, _)| (*at, *writer) != (place, user));
    }

    /// Forgets what is older than 6 s; `true` if anything went.
    pub(crate) fn expire(&mut self, now: Instant) -> bool {
        let before = self.writers.len();
        self.writers
            .retain(|(_, _, at)| now.saturating_duration_since(*at) < SHOWN_FOR);
        self.writers.len() != before
    }

    /// Who writes in `place` at `now`, the first writer first.
    pub(crate) fn writers(&self, place: At, now: Instant) -> Vec<UserId> {
        self.writers
            .iter()
            .filter(|(at, _, since)| {
                *at == place && now.saturating_duration_since(*since) < SHOWN_FOR
            })
            .map(|(_, user, _)| *user)
            .collect()
    }

    /// Is anyone shown writing? The engine refreshes the screen meanwhile.
    pub(crate) fn any(&self) -> bool {
        !self.writers.is_empty()
    }

    /// Forgets a server: its connection starts again.
    pub(crate) fn forget(&mut self, server: ServerId) {
        self.writers.retain(|((at, _), _, _)| *at != server);
        self.sent.retain(|((at, _), _)| *at != server);
    }

    /// May I signal that I write in `place` now? Once every 3 s at most;
    /// `true` records the signal.
    pub(crate) fn may_send(&mut self, place: At, now: Instant) -> bool {
        match self.sent.iter_mut().find(|(at, _)| *at == place) {
            Some((_, last)) if now.saturating_duration_since(*last) < SENT_EVERY => false,
            Some((_, last)) => {
                *last = now;
                true
            }
            None => {
                self.sent.push((place, now));
                true
            }
        }
    }
}

/// Does my status let others see me write (F286 extended)? Not while
/// Invisible out of voice on this server.
pub(crate) fn shows_typing(status: Status, in_voice_here: bool) -> bool {
    status != Status::Invisible || in_voice_here
}

impl AppModel {
    /// The draft changed from `before`: in a displayed conversation, the
    /// others learn that I write, at most once every 3 s (F327).
    pub(super) fn draft_typed(&mut self, before: &str, states: &dyn ServerStates) -> Vec<Command> {
        let draft = self.composer.draft().text();
        if draft == before || draft.is_empty() || self.composer.editing().is_some() {
            return Vec::new();
        }
        let Some((server, channel)) = self.current() else {
            return Vec::new();
        };
        let online = self.slot(server).is_some_and(super::Slot::is_online);
        // Nothing is relayed from a read-only conversation anyway.
        let conversation = states
            .state(server)
            .and_then(|state| state.place(channel))
            .is_some_and(|place| match place {
                PlaceInfo::Conversation(conversation) => {
                    conversation.state() == ConversationState::Open
                }
                PlaceInfo::Channel(_) => false,
            });
        let in_voice_here = states
            .active_voice()
            .is_some_and(|(voice, _)| voice == server);
        if !online || !conversation || !shows_typing(self.status_now(states), in_voice_here) {
            return Vec::new();
        }
        let now = self.storage.clock.now();
        if !self.direct.typing.may_send((server, channel), now) {
            return Vec::new();
        }
        vec![Command::Request {
            server,
            message: ClientMessage::Direct(DirectRequest::Typing {
                channel_id: channel,
            }),
            purpose: Purpose::Typing,
        }]
    }

    /// A signal received: another participant writes (F327).
    pub(super) fn typing_received(&mut self, server: ServerId, channel: ChannelId, user: UserId) {
        let now = self.storage.clock.now();
        self.direct.typing.received((server, channel), user, now);
    }

    /// Is anyone shown writing? While so, the engine refreshes the screen.
    pub(crate) fn typing_shown(&self) -> bool {
        self.direct.typing.any()
    }

    /// The engine's refresh: those silent for 6 s are no longer shown.
    pub(crate) fn typing_tick(&mut self) {
        let now = self.storage.clock.now();
        self.direct.typing.expire(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(place: u64) -> At {
        (ServerId(1), ChannelId::new(place).unwrap())
    }

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    /// F327: shown 6 s after the last signal, gone at the message, in the
    /// order of the first signal.
    #[test]
    fn a_writer_is_shown_six_seconds_or_until_the_message() {
        let start = Instant::now();
        let mut typing = Typing::default();
        typing.received(at(5), user(2), start);
        typing.received(at(5), user(3), start + Duration::from_secs(1));
        typing.received(at(5), user(2), start + Duration::from_secs(4));
        assert_eq!(
            typing.writers(at(5), start + Duration::from_secs(4)),
            [user(2), user(3)]
        );
        assert!(typing.writers(at(6), start).is_empty(), "another place");
        let later = start + Duration::from_secs(7);
        assert_eq!(typing.writers(at(5), later), [user(2)]);
        assert!(typing.expire(later));
        typing.sent_message(at(5), user(2));
        assert!(typing.writers(at(5), later).is_empty());
        assert!(!typing.any());
    }

    /// F327: one signal of mine per 3 s in a place, another place apart.
    #[test]
    fn my_signal_goes_once_every_three_seconds() {
        let start = Instant::now();
        let mut typing = Typing::default();
        let sent: Vec<bool> = [0, 1_000, 2_900, 3_000, 4_000]
            .into_iter()
            .map(|ms| typing.may_send(at(5), start + Duration::from_millis(ms)))
            .collect();
        assert_eq!(sent, [true, false, false, true, false]);
        assert!(typing.may_send(at(6), start));
    }

    /// F286 extended: Invisible out of voice, nothing goes.
    #[test]
    fn invisible_out_of_voice_shows_no_typing() {
        assert!(!shows_typing(Status::Invisible, false));
        assert!(shows_typing(Status::Invisible, true));
        for status in [Status::Online, Status::Away, Status::DoNotDisturb] {
            assert!(shows_typing(status, false));
        }
    }
}

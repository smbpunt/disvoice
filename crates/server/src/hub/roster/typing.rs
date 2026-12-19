//! "Typing" and readings of the conversations (F327, F328, F286 extended):
//! the registry is the only one to know whether a session is shown to the
//! others, so it decides whether what it does there is published. Nothing
//! of it is kept beyond `TYPING_INTERVAL_SECS`, nor beyond the session.

use disvoice_protocol::{ChannelId, TYPING_INTERVAL_SECS, Timestamp, UserId};

use super::Roster;
use super::visibility::{Presence, Watcher};

/// Milliseconds between two "typing" of a session in one conversation.
const INTERVAL_MILLIS: i64 = TYPING_INTERVAL_SECS as i64 * 1000;

/// The last "typing" relayed for a session, per conversation, in the last
/// `TYPING_INTERVAL_SECS`: older ones are dropped at each new one.
#[derive(Debug, Default)]
pub(crate) struct TypingSlots(Vec<(ChannelId, Timestamp)>);

impl TypingSlots {
    /// Is a "typing" in `channel` at `at` relayed? Not when one was
    /// relayed there less than `TYPING_INTERVAL_SECS` before (F327).
    pub(crate) fn admit(&mut self, channel: ChannelId, at: Timestamp) -> bool {
        self.0.retain(|(_, last)| at.0 - last.0 < INTERVAL_MILLIS);
        if self.0.iter().any(|(place, _)| *place == channel) {
            return false;
        }
        self.0.push((channel, at));
        true
    }

    /// The session no longer takes part in `channel`: nothing of it remains.
    pub(crate) fn forget(&mut self, channel: ChannelId) {
        self.0.retain(|(place, _)| *place != channel);
    }
}

impl Roster {
    /// Is `user` connected and shown to the others? An invisible member out
    /// of voice is not: neither their "typing" nor their readings are
    /// published (F286 extended).
    pub(crate) fn shows_activity(&self, user: UserId) -> bool {
        self.entries
            .get(&user)
            .is_some_and(|entry| entry.seen_by(Watcher::Other) != Presence::Hidden)
    }

    /// Is a "typing" of `user` in `channel` at `at` relayed? Not when
    /// `user` is hidden from the others, nor when they already typed there
    /// less than 3 s before (F327); asked before anything is read, so that
    /// an ignored "typing" costs nothing more.
    pub(crate) fn admit_typing(&mut self, user: UserId, channel: ChannelId, at: Timestamp) -> bool {
        if !self.shows_activity(user) {
            return false;
        }
        self.entries
            .get_mut(&user)
            .is_some_and(|entry| entry.typing.admit(channel, at))
    }

    /// `user` left conversation `channel`: their "typing" there is
    /// forgotten, so that nothing survives under an identifier that another
    /// place may take again.
    pub(crate) fn forget_typing(&mut self, user: UserId, channel: ChannelId) {
        if let Some(entry) = self.entries.get_mut(&user) {
            entry.typing.forget(channel);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(id: u64) -> ChannelId {
        ChannelId::new(id).unwrap()
    }

    /// F327: one "typing" per conversation every 3 s; another conversation
    /// is counted apart; a forgotten conversation starts again.
    #[test]
    fn one_typing_per_conversation_every_three_seconds() {
        let mut slots = TypingSlots::default();
        assert!(slots.admit(place(1), Timestamp(0)));
        assert!(!slots.admit(place(1), Timestamp(2_999)));
        assert!(slots.admit(place(2), Timestamp(2_999)));
        assert!(slots.admit(place(1), Timestamp(3_000)));
        assert!(!slots.admit(place(2), Timestamp(3_000)));
        slots.forget(place(2));
        assert!(slots.admit(place(2), Timestamp(3_001)));
        assert!(slots.0.len() <= 2, "nothing older than 3 s is kept");
    }
}

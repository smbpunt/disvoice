//! Who speaks (F25), or speaks with priority (F429, F441), and in which voice
//! channel: pure logic, without network. Kept apart from the seats, so that
//! neither state follows a move nor enters a snapshot.

use std::collections::BTreeMap;

use disvoice_protocol::{ChannelId, UserId};

/// Ongoing speakers, each with the channel where they started.
#[derive(Debug, Default)]
pub(crate) struct Speakers {
    channels: BTreeMap<UserId, ChannelId>,
}

impl Speakers {
    /// `user` speaks in `channel`; `false` if they already do.
    pub(crate) fn start(&mut self, user: UserId, channel: ChannelId) -> bool {
        self.channels.insert(user, channel) != Some(channel)
    }

    /// `user` no longer speaks; returns the channel where they did.
    pub(crate) fn end(&mut self, user: UserId) -> Option<ChannelId> {
        self.channels.remove(&user)
    }

    /// Speakers of `channel`, by increasing user.
    pub(crate) fn in_channel(&self, channel: ChannelId) -> Vec<UserId> {
        self.channels
            .iter()
            .filter(|(_, started)| **started == channel)
            .map(|(user, _)| *user)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_speaker_starts_once_and_ends_once_in_their_channel() {
        let user = |id| UserId::new(id).unwrap();
        let channel = |id| ChannelId::new(id).unwrap();
        let mut speakers = Speakers::default();
        assert_eq!(speakers.end(user(1)), None);
        assert!(speakers.start(user(2), channel(5)));
        assert!(!speakers.start(user(2), channel(5)));
        assert!(speakers.start(user(1), channel(5)));
        assert!(speakers.start(user(3), channel(6)));
        assert_eq!(speakers.in_channel(channel(5)), [user(1), user(2)]);
        assert_eq!(speakers.end(user(2)), Some(channel(5)));
        assert_eq!(speakers.end(user(2)), None);
        assert_eq!(speakers.in_channel(channel(5)), [user(1)]);
    }
}

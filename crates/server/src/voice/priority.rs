//! Priority speakers (F429, F441): pure logic, without network. Who speaks
//! with priority, and in which voice channel. Kept apart from the seats, so
//! that the priority follows neither a move nor a snapshot.

use std::collections::BTreeMap;

use disvoice_protocol::{ChannelId, UserId};

/// Ongoing priority speakers, each with the channel where they started.
#[derive(Debug, Default)]
pub(crate) struct PrioritySpeakers {
    channels: BTreeMap<UserId, ChannelId>,
}

impl PrioritySpeakers {
    /// `user` speaks with priority in `channel`; `false` if they already do.
    pub(crate) fn start(&mut self, user: UserId, channel: ChannelId) -> bool {
        self.channels.insert(user, channel) != Some(channel)
    }

    /// `user` no longer speaks with priority; returns the channel where they
    /// did.
    pub(crate) fn end(&mut self, user: UserId) -> Option<ChannelId> {
        self.channels.remove(&user)
    }

    /// Priority speakers of `channel`, by increasing user.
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
    fn a_priority_starts_once_and_ends_once_in_its_channel() {
        let user = |id| UserId::new(id).unwrap();
        let channel = |id| ChannelId::new(id).unwrap();
        let mut speakers = PrioritySpeakers::default();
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

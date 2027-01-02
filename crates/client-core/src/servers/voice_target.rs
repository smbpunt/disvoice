//! A single active voice channel at a time, across all servers (F07).
//! Pure logic: says which server to leave when joining another.
//! Plus, on the manager side, the chosen microphone/headset state, common to all
//! servers (F140), and the active voice channel told to the connections.

use disvoice_protocol::{ChannelId, SelfVoice};

use super::ServerManager;
use super::events::{ServerId, VoiceStatus};

impl ServerManager {
    /// Microphone and headset chosen (F140), `open` at the start: sent in
    /// each `join_voice`, reconnection included, and by `set_self_voice`
    /// to the server where we are seated as soon as they change. One this
    /// version does not know is never sent: it has no written form (F622).
    pub fn set_self_voice(&self, state: SelfVoice) {
        if state == SelfVoice::Unknown {
            return;
        }
        self.self_voice.send_if_modified(|current| {
            let changed = *current != state;
            *current = state;
            changed
        });
    }

    /// Follows the active voice channel from a server's voice session.
    pub(super) fn voice_changed(&mut self, server: ServerId, status: &VoiceStatus) {
        match status {
            VoiceStatus::Left | VoiceStatus::Refused(..) => {
                self.voice.lost(server);
                self.publish_active();
            }
            // The targeted channel follows the session (move by an admin).
            VoiceStatus::Joining(channel) | VoiceStatus::Connected(channel) => {
                self.voice.moved(server, *channel);
            }
            VoiceStatus::Interrupted(_) | VoiceStatus::Unreachable(_) => {}
        }
    }

    /// Tells the connections which server carries the active voice channel.
    pub(super) fn publish_active(&self) {
        let server = self.voice.server();
        self.active.send_if_modified(|active| {
            let changed = *active != server;
            *active = server;
            changed
        });
    }
}

/// Voice channel where the user wants to be, if there is one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct VoiceTarget {
    current: Option<(ServerId, ChannelId)>,
}

impl VoiceTarget {
    /// Join `channel` on `server`; returns the server to leave first,
    /// if it is another. On the same server, `join_voice` is enough: the
    /// server leaves the old channel itself.
    pub(crate) fn join(&mut self, server: ServerId, channel: ChannelId) -> Option<ServerId> {
        let leave = self
            .current
            .map(|(previous, _)| previous)
            .filter(|previous| *previous != server);
        self.current = Some((server, channel));
        leave
    }

    /// Leave voice; returns the server to notify.
    pub(crate) fn leave(&mut self) -> Option<ServerId> {
        self.current.take().map(|(server, _)| server)
    }

    /// `server` no longer has a voice channel (channel deleted, connection
    /// stopped...): if it was the target, there is none any more.
    pub(crate) fn lost(&mut self, server: ServerId) {
        if self.server() == Some(server) {
            self.current = None;
        }
    }

    /// `server` reopens its session in `channel` (moved by an admin,
    /// F110): if it is the target, it follows that channel.
    pub(crate) fn moved(&mut self, server: ServerId, channel: ChannelId) {
        if self.server() == Some(server) {
            self.current = Some((server, channel));
        }
    }

    /// Server and channel targeted.
    pub(crate) fn current(&self) -> Option<(ServerId, ChannelId)> {
        self.current
    }

    /// Server targeted.
    pub(crate) fn server(&self) -> Option<ServerId> {
        self.current.map(|(server, _)| server)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(id: u64) -> ChannelId {
        ChannelId::new(id).unwrap()
    }

    const A: ServerId = ServerId(1);
    const B: ServerId = ServerId(2);

    #[test]
    fn joining_another_server_leaves_the_previous_one() {
        let mut target = VoiceTarget::default();
        assert_eq!(target.join(A, channel(1)), None);
        assert_eq!(target.join(B, channel(7)), Some(A));
        assert_eq!(target.current(), Some((B, channel(7))));
    }

    #[test]
    fn moving_on_the_same_server_needs_no_leave() {
        let mut target = VoiceTarget::default();
        target.join(A, channel(1));
        assert_eq!(target.join(A, channel(2)), None);
        assert_eq!(target.current(), Some((A, channel(2))));
    }

    #[test]
    fn a_move_by_an_admin_is_followed_on_the_target_server_only() {
        let mut target = VoiceTarget::default();
        target.join(A, channel(1));
        target.moved(B, channel(5));
        assert_eq!(target.current(), Some((A, channel(1))));
        target.moved(A, channel(2));
        assert_eq!(target.current(), Some((A, channel(2))));
    }

    #[test]
    fn leaving_and_losing_clear_the_target() {
        let mut target = VoiceTarget::default();
        target.join(A, channel(1));
        assert_eq!(target.leave(), Some(A));
        assert_eq!(target.leave(), None);
        target.join(A, channel(1));
        target.lost(B);
        assert_eq!(target.server(), Some(A));
        target.lost(A);
        assert_eq!(target.current(), None);
    }
}

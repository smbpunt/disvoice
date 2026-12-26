//! What the server closes of my microphone (F108, F431), announced to the
//! microphone gate as soon as it is received.

use disvoice_protocol::{Role, ServerMessage, ServerMute};

use super::Online;
use crate::cut::CutTicket;

impl Online<'_> {
    /// Announces to the microphone gate what this message closes: the
    /// microphone, or the priority speaker key when I lose the admin role
    /// (F431).
    pub(super) fn announced_cut(&self, message: &ServerMessage) -> Option<CutTicket> {
        if self.cuts_my_microphone(message) {
            return Some(self.link.shared.cuts.announce());
        }
        if let ServerMessage::RoleChanged { user_id, role } = message
            && *user_id == self.me
        {
            return self.announced_role(*role);
        }
        None
    }

    /// Announces the loss of the right to speak with priority, for a member
    /// of the active voice's server.
    pub(super) fn announced_role(&self, role: Role) -> Option<CutTicket> {
        match role {
            Role::Admin => None,
            Role::Member => self
                .link
                .is_active()
                .then(|| self.link.shared.cuts.announce_priority_loss()),
        }
    }

    /// Does this message close my microphone on the active voice's server
    /// (F108)?
    fn cuts_my_microphone(&self, message: &ServerMessage) -> bool {
        let muted = matches!(
            message,
            ServerMessage::ServerMuteChanged { user_id, state: ServerMute::Muted }
            | ServerMessage::VoiceJoined { user_id, server_mute: ServerMute::Muted, .. }
                if *user_id == self.me
        );
        muted && self.link.is_active()
    }
}

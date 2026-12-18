//! Interface-side voice moderation (F108–F111): actions of a member's
//! card, offered to admins only, never on oneself; the microphone cut to
//! a member seen connected, moving and removal while they are in voice
//! (`member_card::rights`), translated into requests. The target
//! is notified by the events banner (`alerts`, F134). The server remains
//! the only judge of rights.

use disvoice_protocol::{ClientMessage, ServerMute};

use super::super::command::{Command, Purpose};
use super::super::intent::Moderation;
use super::super::states::ServerStates;
use super::AppModel;
use super::member_card::rights::CardAction;
use crate::i18n::AdminAction;

/// Request of a moderation action and its name, to explain a refusal.
fn request(action: Moderation) -> (ClientMessage, AdminAction) {
    match action {
        Moderation::ServerMute(user_id, state) => {
            let label = match state {
                ServerMute::Muted => AdminAction::ServerMute,
                ServerMute::Unmuted => AdminAction::ServerUnmute,
            };
            (ClientMessage::ServerMute { user_id, state }, label)
        }
        Moderation::Move(user_id, channel_id) => (
            ClientMessage::MoveVoice {
                user_id,
                channel_id,
            },
            AdminAction::MoveVoice,
        ),
        Moderation::RemoveFromVoice(user_id) => (
            ClientMessage::RemoveFromVoice { user_id },
            AdminAction::RemoveFromVoice,
        ),
    }
}

impl AppModel {
    /// Voice action of the open card, for an admin, on a member in voice
    /// (F108, F110, F111, F310).
    pub(super) fn moderate(
        &mut self,
        action: Moderation,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(card) = self.card() else {
            return Vec::new();
        };
        let server = card.server;
        let needed = match action {
            Moderation::ServerMute(..) => CardAction::Mute,
            Moderation::Move(..) | Moderation::RemoveFromVoice(_) => CardAction::Voice,
        };
        if action.target() != card.user || !self.card_offers(needed, states) {
            return Vec::new();
        }
        let (message, action) = request(action);
        vec![Command::Request {
            server,
            message,
            purpose: Purpose::Admin(action),
        }]
    }
}

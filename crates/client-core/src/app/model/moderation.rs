//! Interface-side voice moderation (F108–F111): menu of a participant,
//! offered to admins only and never on oneself (decided here, from the
//! role), translated into requests. The target is notified by the events
//! banner (`alerts`, F134). The server remains the only judge of rights.

use disvoice_protocol::{ClientMessage, Role, ServerMute, UserId};

use super::super::command::{Command, Purpose};
use super::super::intent::Moderation;
use super::super::panels::Panel;
use super::super::states::ServerStates;
use super::AppModel;
use crate::i18n::AdminAction;
use crate::state::ServerState;

/// Can an admin moderate this user from their card? Never
/// oneself (the server refuses it); a member does not see the menu.
pub(crate) fn can_moderate(state: &ServerState, target: UserId) -> bool {
    state.role() == Role::Admin && target != state.user_id()
}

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
    /// Action of the open card's menu, for an admin (F108, F110,
    /// F111).
    pub(super) fn moderate(
        &mut self,
        action: Moderation,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(Panel::User(card)) = &self.panel else {
            return Vec::new();
        };
        let card = *card;
        let allowed = states
            .state(card.server)
            .is_some_and(|state| can_moderate(state, card.user));
        if action.target() != card.user || !allowed {
            return Vec::new();
        }
        let (message, action) = request(action);
        vec![Command::Request {
            server: card.server,
            message,
            purpose: Purpose::Admin(action),
        }]
    }
}

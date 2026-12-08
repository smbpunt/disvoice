//! Modération vocale côté interface (F108–F111) : menu d'un participant,
//! proposé aux seuls admins et jamais sur soi-même (décidé ici, à partir du
//! rôle), traduit en requêtes. La cible est prévenue par le bandeau des
//! événements (`alerts`, F134). Le serveur reste seul juge des droits.

use disvoice_protocol::{ClientMessage, Role, ServerMute, UserId};

use super::super::command::{Command, Purpose};
use super::super::intent::Moderation;
use super::super::panels::Panel;
use super::super::states::ServerStates;
use super::AppModel;
use crate::i18n::AdminAction;
use crate::state::ServerState;

/// Un admin peut-il modérer cet utilisateur depuis sa fiche ? Jamais
/// soi-même (le serveur le refuse) ; un membre ne voit pas le menu.
pub(crate) fn can_moderate(state: &ServerState, target: UserId) -> bool {
    state.role() == Role::Admin && target != state.user_id()
}

/// Requête d'une action de modération et son nom, pour expliquer un refus.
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
    /// Action du menu de la fiche ouverte, pour un admin (F108, F110,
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

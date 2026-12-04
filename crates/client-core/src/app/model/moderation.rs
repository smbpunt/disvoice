//! Modération vocale côté interface (F108–F111) : menu d'un participant,
//! proposé aux seuls admins et jamais sur soi-même (décidé ici, à partir du
//! rôle), traduit en requêtes ; la cible est prévenue d'une coupure ou d'un
//! déplacement subi (F109, F110). Le serveur reste seul juge des droits.

use disvoice_protocol::{ChannelId, ClientMessage, Role, ServerMute, UserId};

use super::super::command::{Command, Purpose};
use super::super::intent::Moderation;
use super::super::panels::Panel;
use super::super::states::ServerStates;
use super::AppModel;
use crate::servers::ServerId;
use crate::state::ServerState;

/// Un admin peut-il modérer cet utilisateur depuis sa fiche ? Jamais
/// soi-même (le serveur le refuse) ; un membre ne voit pas le menu.
pub(crate) fn can_moderate(state: &ServerState, target: UserId) -> bool {
    state.role() == Role::Admin && target != state.user_id()
}

/// Requête d'une action de modération et sa description, pour expliquer
/// un refus.
fn request(action: Moderation) -> (ClientMessage, &'static str) {
    match action {
        Moderation::ServerMute(user_id, state) => {
            let label = match state {
                ServerMute::Muted => "Coupure du micro",
                ServerMute::Unmuted => "Rétablissement du micro",
            };
            (ClientMessage::ServerMute { user_id, state }, label)
        }
        Moderation::Move(user_id, channel_id) => (
            ClientMessage::MoveVoice {
                user_id,
                channel_id,
            },
            "Déplacement",
        ),
        Moderation::RemoveFromVoice(user_id) => (
            ClientMessage::RemoveFromVoice { user_id },
            "Sortie du vocal",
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
        let (message, label) = request(action);
        vec![Command::Request {
            server: card.server,
            message,
            purpose: Purpose::Admin(label),
        }]
    }

    /// `server_mute_changed` : la cible est prévenue (F109).
    pub(super) fn server_mute_changed(
        &mut self,
        server: ServerId,
        user: UserId,
        mute: ServerMute,
        states: &dyn ServerStates,
    ) {
        let Some(state) = states.state(server) else {
            return;
        };
        if state.user_id() != user {
            return;
        }
        let name = state.name();
        self.notice = Some(match mute {
            ServerMute::Muted => format!(
                "Un admin de « {name} » a coupé votre micro : seul un admin peut le rétablir"
            ),
            ServerMute::Unmuted => format!("Un admin de « {name} » a rétabli votre micro"),
        });
    }

    /// `voice_moved` : on est déplacé par un admin (F110).
    pub(super) fn voice_moved(
        &mut self,
        server: ServerId,
        channel: ChannelId,
        states: &dyn ServerStates,
    ) {
        let name = states
            .state(server)
            .and_then(|state| {
                state
                    .channels()
                    .iter()
                    .find(|known| known.id == channel)
                    .map(|known| known.name.to_string())
            })
            .map_or_else(
                || "un autre canal vocal".to_owned(),
                |name| format!("« {name} »"),
            );
        self.notice = Some(format!("Un admin vous a déplacé dans {name}"));
    }
}

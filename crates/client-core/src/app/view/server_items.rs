//! Serveurs ajoutés (F05) : initiales, état, non-lus (F35) et mentions non
//! lues (F115). La liste n'est plus lue par l'interface, seulement par les
//! tests ; nom et pastille d'état servent aussi aux cartes de « Vos
//! serveurs ».

use super::super::home;
use super::super::model::{AppModel, Slot};
use super::super::monogram::Monogram;
use super::super::states::ServerStates;
use super::{ConnectionBadge, ServerItem, badge};
use crate::i18n::ConnectionText;
use crate::servers::ConnectionStatus;
use crate::state::ServerState;

/// Serveurs, dans l'ordre de la liste.
pub(super) fn items(model: &AppModel, states: &dyn ServerStates) -> Vec<ServerItem> {
    model
        .slots
        .iter()
        .map(|slot| {
            let state = states.state(slot.id);
            let name = name(slot, state);
            ServerItem {
                id: slot.id,
                monogram: Monogram::of(&name),
                name,
                badge: connection_badge(&slot.status),
                status: ConnectionText::Status(slot.status.clone(), model.zone).text(model.lang()),
                unread: state.and_then(|state| badge(state.total_unread())),
                mentions: state.and_then(|state| {
                    badge(home::server_activity(state, model.interface.reply_notice).mentions())
                }),
                in_voice: states
                    .active_voice()
                    .is_some_and(|(server, _)| server == slot.id),
            }
        })
        .collect()
}

/// Nom du serveur une fois connu, son adresse avant.
pub(super) fn name(slot: &Slot, state: Option<&ServerState>) -> String {
    state.map_or_else(
        || slot.saved.address.to_string(),
        |state| state.name().to_string(),
    )
}

pub(super) fn connection_badge(status: &ConnectionStatus) -> ConnectionBadge {
    match status {
        ConnectionStatus::Connecting => ConnectionBadge::Connecting,
        ConnectionStatus::Connected => ConnectionBadge::Online,
        ConnectionStatus::Reconnecting { .. } => ConnectionBadge::Reconnecting,
        ConnectionStatus::Stopped(_) => ConnectionBadge::Offline,
    }
}

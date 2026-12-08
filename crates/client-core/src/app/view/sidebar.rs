//! Barre latérale des serveurs (F05) : icône, état, non-lus (F35) et
//! mentions non lues (F115).

use super::super::model::{AppModel, Slot};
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
                initials: initials(&name),
                name,
                badge: connection_badge(&slot.status),
                status: ConnectionText::Status(slot.status.clone(), model.zone).text(model.lang()),
                unread: state.and_then(|state| badge(state.total_unread())),
                mentions: state.and_then(|state| badge(state.total_unread_mentions())),
                selected: model.selected == Some(slot.id),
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

/// Premières lettres des deux premiers mots, en majuscules.
fn initials(name: &str) -> String {
    name.split_whitespace()
        .take(2)
        .filter_map(|word| word.chars().next())
        .flat_map(char::to_uppercase)
        .collect()
}

fn connection_badge(status: &ConnectionStatus) -> ConnectionBadge {
    match status {
        ConnectionStatus::Connecting => ConnectionBadge::Connecting,
        ConnectionStatus::Connected => ConnectionBadge::Online,
        ConnectionStatus::Reconnecting { .. } => ConnectionBadge::Reconnecting,
        ConnectionStatus::Stopped(_) => ConnectionBadge::Offline,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_take_two_words() {
        assert_eq!(initials("chez nous les amis"), "CN");
        assert_eq!(initials("éclair"), "É");
        assert_eq!(initials("127.0.0.1:7443"), "1");
    }
}

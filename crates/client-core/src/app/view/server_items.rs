//! Added servers (F05): initials, state, unreads (F35) and unread
//! mentions (F115). The list is no longer read by the interface, only by
//! the tests; name and state pill also serve the cards of "Your
//! servers".

use super::super::home;
use super::super::model::{AppModel, Slot};
use super::super::monogram::Monogram;
use super::super::states::ServerStates;
use super::{ConnectionBadge, ServerItem, badge};
use crate::i18n::ConnectionText;
use crate::servers::ConnectionStatus;
use crate::state::ServerState;

/// Servers, in list order.
pub(super) fn items(model: &AppModel, states: &dyn ServerStates) -> Vec<ServerItem> {
    model
        .slots
        .iter()
        .map(|slot| {
            let state = states.state(slot.id);
            let name = name(slot, state);
            let activity = state.map(|state| home::server_activity(state, model.counting(slot.id)));
            ServerItem {
                id: slot.id,
                monogram: Monogram::of(&name),
                name,
                badge: connection_badge(&slot.status),
                status: ConnectionText::Status(slot.status.clone(), model.zone).text(model.lang()),
                unread: activity.and_then(|activity| badge(activity.unread)),
                mentions: activity.and_then(|activity| badge(activity.mentions())),
                in_voice: states
                    .active_voice()
                    .is_some_and(|(server, _)| server == slot.id),
            }
        })
        .collect()
}

/// Server name once known, its address before.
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

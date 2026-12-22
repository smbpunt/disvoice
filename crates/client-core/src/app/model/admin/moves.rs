//! Moves of the administration menu (F13): a category among the others, a
//! channel among its neighbours or to the next category.

use disvoice_protocol::{ChannelId, ClientMessage, Position};

use super::Request;
use crate::app::intent::{AdminTarget, Step};
use crate::app::panels::admin::{moved, next_category};
use crate::i18n::AdminAction;
use crate::state::ServerState;

/// Moves up or down among the neighbours: categories among themselves, a
/// channel among those of its category.
pub(super) fn move_target(state: &ServerState, target: AdminTarget, step: Step) -> Option<Request> {
    match target {
        AdminTarget::Category(category_id) => {
            let categories = state.categories();
            let index = categories.iter().position(|c| c.id == category_id)?;
            let position = moved(index, categories.len(), step)?;
            let message = ClientMessage::MoveCategory {
                category_id,
                position,
            };
            Some((message, AdminAction::MoveCategory))
        }
        AdminTarget::Channel(channel_id) => {
            let channel = state.channels().iter().find(|c| c.id == channel_id)?;
            let siblings: Vec<ChannelId> = state
                .channels()
                .iter()
                .filter(|other| other.category_id == channel.category_id)
                .map(|other| other.id)
                .collect();
            let index = siblings.iter().position(|id| *id == channel_id)?;
            let position = moved(index, siblings.len(), step)?;
            let message = ClientMessage::MoveChannel {
                channel_id,
                category_id: channel.category_id,
                position,
            };
            Some((message, AdminAction::MoveChannel))
        }
    }
}

/// Moves a channel to the end of the next category.
pub(super) fn move_to_next_category(state: &ServerState, channel_id: ChannelId) -> Option<Request> {
    let channel = state.channels().iter().find(|c| c.id == channel_id)?;
    let category_id = next_category(channel.category_id, state.categories());
    let count = state
        .channels()
        .iter()
        .filter(|other| other.category_id == category_id)
        .count();
    let message = ClientMessage::MoveChannel {
        channel_id,
        category_id,
        position: Position(u32::try_from(count).ok()?),
    };
    Some((message, AdminAction::MoveChannel))
}

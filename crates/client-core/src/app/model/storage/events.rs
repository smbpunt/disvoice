//! What the server events change for the storage of the admin menu: a
//! preview shown becomes outdated when an event can make more leave than
//! shown (messages only age with time, which the age of the preview
//! covers; a new message counts for the cleanups of its channel, a pin
//! for the retention of its channel or for the purge of the direct
//! messages, a reconnection for every deletion, events may have been
//! missed). The durations of a channel follow what the server says of it.

use disvoice_protocol::{ChannelId, CleanupAction, ServerMessage};

use super::super::super::panels::storage::{Removal, Stage};
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::admin_panel;
use crate::servers::{ServerEvent, ServerEventKind};

impl AppModel {
    /// Follows the server events for the storage of the admin menu.
    pub(crate) fn storage_event(&mut self, event: &ServerEvent, states: &dyn ServerStates) {
        let Some(panel) = admin_panel(&mut self.panel).filter(|panel| panel.server == event.server)
        else {
            return;
        };
        let tab = &mut panel.storage;
        // Read again from the server: what was sent before the cut is either
        // there or lost.
        if matches!(event.kind, ServerEventKind::Synchronized) {
            tab.retention_sent.clear();
            tab.retention_confirmed = None;
        }
        if let Some(state) = states.state(event.server) {
            tab.follow_retention(|channel| state.channel(channel));
        }
        let Some(removing) = tab.removing.as_mut() else {
            return;
        };
        let Stage::Shown(preview) = &mut removing.stage else {
            return;
        };
        if outdates(removing.removal, &event.kind) {
            preview.outdated = true;
        }
    }
}

/// Can this event make `removal` remove more than its preview said?
fn outdates(removal: Removal, event: &ServerEventKind) -> bool {
    match event {
        ServerEventKind::Synchronized => true,
        ServerEventKind::Message(message) => message_outdates(removal, message),
        ServerEventKind::Status(_) | ServerEventKind::Voice(_) => false,
    }
}

/// Same question for a server message: a new message of the channel, or a
/// pin that a retention spares.
fn message_outdates(removal: Removal, message: &ServerMessage) -> bool {
    if let ServerMessage::MessageCreated { message } = message {
        return match removal {
            Removal::Cleanup(CleanupAction::ChannelMessages { channel_id }) => {
                message.channel_id == channel_id
            }
            Removal::Cleanup(CleanupAction::ChannelFiles { channel_id }) => {
                message.channel_id == channel_id && !message.content.attachments().is_empty()
            }
            Removal::Cleanup(
                CleanupAction::FilesOlderThan { .. }
                | CleanupAction::File { .. }
                | CleanupAction::DirectMessagesOlderThan { .. },
            )
            | Removal::Retention(_) => false,
        };
    }
    if let ServerMessage::MessagePinned { channel_id, .. }
    | ServerMessage::MessageUnpinned { channel_id, .. } = message
    {
        // The purge of the direct messages spares the pinned (F370); the
        // event does not say whether the place is a conversation.
        let purge = match removal {
            Removal::Cleanup(CleanupAction::DirectMessagesOlderThan { .. }) => true,
            Removal::Cleanup(
                CleanupAction::ChannelMessages { .. }
                | CleanupAction::ChannelFiles { .. }
                | CleanupAction::FilesOlderThan { .. }
                | CleanupAction::File { .. },
            )
            | Removal::Retention(_) => false,
        };
        return purge || retention_of(removal) == Some(*channel_id);
    }
    false
}

/// Channel of a retention preview.
fn retention_of(removal: Removal) -> Option<ChannelId> {
    match removal {
        Removal::Retention(draft) => Some(draft.channel),
        Removal::Cleanup(_) => None,
    }
}

//! What the server events change for the storage of the admin menu: a
//! preview shown becomes outdated when an event can make more leave than
//! shown (messages only age with time, which the age of the preview
//! covers; a new message counts for the cleanups of its channel, a pin for
//! the purge of the direct messages, a reconnection for every deletion,
//! events may have been missed).

use disvoice_protocol::{CleanupAction, ServerMessage};

use super::super::super::panels::storage::Stage;
use super::super::AppModel;
use super::admin_panel;
use crate::servers::{ServerEvent, ServerEventKind};

impl AppModel {
    /// Follows the server events for the storage of the admin menu.
    pub(crate) fn storage_event(&mut self, event: &ServerEvent) {
        let Some(panel) = admin_panel(&mut self.panel).filter(|panel| panel.server == event.server)
        else {
            return;
        };
        let Some(removing) = panel.storage.removing.as_mut() else {
            return;
        };
        let Stage::Shown(preview) = &mut removing.stage else {
            return;
        };
        if outdates(removing.cleanup, &event.kind) {
            preview.outdated = true;
        }
    }
}

/// Can this event make `cleanup` remove more than its preview said?
fn outdates(cleanup: CleanupAction, event: &ServerEventKind) -> bool {
    match event {
        ServerEventKind::Synchronized => true,
        ServerEventKind::Message(message) => message_outdates(cleanup, message),
        ServerEventKind::Status(_) | ServerEventKind::Voice(_) => false,
    }
}

/// Same question for a server message: a new message of the channel, or a
/// pin that the purge of the direct messages spares.
fn message_outdates(cleanup: CleanupAction, message: &ServerMessage) -> bool {
    if let ServerMessage::MessageCreated { message } = message {
        return match cleanup {
            CleanupAction::ChannelMessages { channel_id } => message.channel_id == channel_id,
            CleanupAction::ChannelFiles { channel_id } => {
                message.channel_id == channel_id && !message.content.attachments().is_empty()
            }
            CleanupAction::FilesOlderThan { .. }
            | CleanupAction::File { .. }
            | CleanupAction::DirectMessagesOlderThan { .. } => false,
        };
    }
    if let ServerMessage::MessagePinned { .. } | ServerMessage::MessageUnpinned { .. } = message {
        // The purge of the direct messages spares the pinned (F370); the
        // event does not say whether the place is a conversation.
        return match cleanup {
            CleanupAction::DirectMessagesOlderThan { .. } => true,
            CleanupAction::ChannelMessages { .. }
            | CleanupAction::ChannelFiles { .. }
            | CleanupAction::FilesOlderThan { .. }
            | CleanupAction::File { .. } => false,
        };
    }
    false
}

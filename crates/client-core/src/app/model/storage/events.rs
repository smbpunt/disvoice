//! What the server events change for the storage of the admin menu: a
//! preview shown becomes outdated when an event can make more leave than
//! shown (messages only age with time, which the age of the preview
//! covers; a new message counts for the cleanups of its channel, a pin
//! for the retention of its channel, a reconnection for every deletion,
//! events may have been missed), and a retention choice closes once the
//! layout shows it applied.

use disvoice_protocol::{ChannelId, ChannelInfo, CleanupAction, ServerMessage};

use super::super::super::panels::storage::{Removal, RetentionDraft, Stage, StoragePanel};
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
        let tab = &mut panel.storage;
        if let ServerEventKind::Message(ServerMessage::LayoutChanged { channels, .. }) = &event.kind
        {
            close_applied(tab, channels);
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

/// The retention choice closes when the server's layout carries it.
fn close_applied(tab: &mut StoragePanel, channels: &[ChannelInfo]) {
    let applied = |draft: RetentionDraft| {
        channels.iter().any(|channel| {
            channel.id == draft.channel
                && (channel.keep_files, channel.keep_messages)
                    == (draft.keep_files, draft.keep_messages)
        })
    };
    if tab.retention.is_some_and(applied) {
        tab.retention = None;
    }
}

/// Can this event make `removal` remove more than its preview said?
fn outdates(removal: Removal, event: &ServerEventKind) -> bool {
    match event {
        ServerEventKind::Synchronized => true,
        ServerEventKind::Message(ServerMessage::MessageCreated { message }) => match removal {
            Removal::Cleanup(CleanupAction::ChannelMessages { channel_id }) => {
                message.channel_id == channel_id
            }
            Removal::Cleanup(CleanupAction::ChannelFiles { channel_id }) => {
                message.channel_id == channel_id && !message.content.attachments().is_empty()
            }
            Removal::Cleanup(CleanupAction::FilesOlderThan { .. } | CleanupAction::File { .. })
            | Removal::Retention(_) => false,
        },
        ServerEventKind::Message(
            ServerMessage::MessagePinned { channel_id, .. }
            | ServerMessage::MessageUnpinned { channel_id, .. },
        ) => retention_of(removal) == Some(*channel_id),
        ServerEventKind::Status(_) | ServerEventKind::Message(_) | ServerEventKind::Voice(_) => {
            false
        }
    }
}

/// Channel of a retention preview.
fn retention_of(removal: Removal) -> Option<ChannelId> {
    match removal {
        Removal::Retention(draft) => Some(draft.channel),
        Removal::Cleanup(_) => None,
    }
}

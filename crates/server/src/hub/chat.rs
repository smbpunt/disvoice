//! Broadcast of a created or edited chat message, in pure logic: each
//! reader receives the message with the quoted-message variant chosen for
//! them by `rights::message_for` (F213).

use disvoice_protocol::{ChatMessage, ServerMessage};

use crate::rights::{self, ChannelPolicy, Viewer};

/// What happens to the broadcast message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChatEvent {
    /// New message (`message_created`).
    Created,
    /// Message edited (`message_edited`).
    Edited,
}

impl ChatEvent {
    /// Event destined to `viewer`, who can read `message`, of a channel
    /// set by `policy`.
    pub(crate) fn server_message_for(
        self,
        viewer: Viewer,
        policy: ChannelPolicy,
        message: &ChatMessage,
    ) -> ServerMessage {
        let message = rights::message_for(viewer, policy, message.clone());
        match self {
            ChatEvent::Created => ServerMessage::MessageCreated { message },
            ChatEvent::Edited => ServerMessage::MessageEdited { message },
        }
    }
}

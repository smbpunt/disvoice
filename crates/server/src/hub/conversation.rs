//! Delivery to the participants of a conversation (F316, F325): the
//! registry does not know the conversations, so each event comes with its
//! readers, chosen beforehand by `direct::rules::readers` from the rights.

use disvoice_protocol::{ChatMessage, ServerMessage, UserId};

use super::chat::ChatEvent;
use crate::rights::ChannelPolicy;

/// A participant who receives an event of a conversation, with the policy
/// of the conversation for them (their floor).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Reader {
    /// Participant.
    pub(crate) user: UserId,
    /// Policy of the conversation for them.
    pub(crate) policy: ChannelPolicy,
}

/// What the readers receive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Delivery {
    /// The same message for each.
    Event(ServerMessage),
    /// A created or edited chat message, with the quoted-message variant
    /// chosen for each (F213).
    Chat(ChatEvent, ChatMessage),
}

impl Delivery {
    /// Message destined to `reader`, connected and seen as `viewer`.
    pub(crate) fn message_for(
        &self,
        reader: Reader,
        viewer: crate::rights::Viewer,
    ) -> ServerMessage {
        match self {
            Delivery::Event(message) => message.clone(),
            Delivery::Chat(event, message) => {
                event.server_message_for(viewer, reader.policy, message)
            }
        }
    }
}

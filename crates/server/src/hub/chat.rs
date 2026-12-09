//! Diffusion d'un message de chat créé ou modifié, en logique pure : chaque
//! lecteur reçoit le message avec la variante du message cité choisie pour
//! lui par `rights::message_for` (F213).

use disvoice_protocol::{ChatMessage, ServerMessage};

use crate::rights::{self, ChannelPolicy, Viewer};

/// Ce qui arrive au message diffusé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChatEvent {
    /// Nouveau message (`message_created`).
    Created,
    /// Message modifié (`message_edited`).
    Edited,
}

impl ChatEvent {
    /// Événement destiné à `viewer`, qui peut lire `message`, d'un canal
    /// réglé par `policy`.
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

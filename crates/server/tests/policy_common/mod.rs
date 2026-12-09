//! Outils des tests d'historique, de non-lus et de canaux réservés : relevé
//! de tout ce qu'une session reçoit jusqu'à un message témoin, et recherche
//! d'une trace d'un canal dans ce relevé.

#![allow(dead_code)]

use disvoice_client_core::Connection;
use disvoice_protocol::{
    ChannelId, ChatMessage, ClientMessage, ErrorCode, MessageBody, MessageId, ServerMessage,
    ServerSnapshot,
};

use crate::support::EVENT_TIMEOUT;

/// Texte d'un message.
pub fn body(text: &str) -> MessageBody {
    MessageBody::new(text).unwrap()
}

/// Canal de ce nom dans l'accueil.
pub fn channel_named(connection: &Connection, name: &str) -> ChannelId {
    connection
        .welcome()
        .server
        .channels
        .iter()
        .find(|channel| channel.name.as_str() == name)
        .unwrap_or_else(|| panic!("canal {name} absent"))
        .id
}

/// Envoie un message et rend sa version diffusée (reçue par l'auteur).
pub async fn post(connection: &mut Connection, channel: ChannelId, text: &str) -> ChatMessage {
    connection.send_message(channel, body(text)).await.unwrap();
    let wanted = |message: &ServerMessage| {
        matches!(message, ServerMessage::MessageCreated { message }
            if message.channel_id == channel && message.body.as_str() == text)
    };
    match collect_until(connection, wanted).await.pop() {
        Some(ServerMessage::MessageCreated { message }) => message,
        other => unreachable!("{other:?}"),
    }
}

/// Tous les messages reçus jusqu'au premier qui vérifie `last`, inclus.
pub async fn collect_until<F>(connection: &mut Connection, last: F) -> Vec<ServerMessage>
where
    F: Fn(&ServerMessage) -> bool,
{
    let collecting = async {
        let mut received = Vec::new();
        loop {
            let message = connection.next_message().await.expect("message du serveur");
            let done = last(&message);
            received.push(message);
            if done {
                return received;
            }
        }
    };
    tokio::time::timeout(EVENT_TIMEOUT, collecting)
        .await
        .expect("message témoin attendu dans le délai")
}

/// Envoie une requête brute et attend sa réponse ; rend aussi les autres
/// messages reçus en attendant, pour les examiner.
pub async fn ask(
    connection: &mut Connection,
    request: ClientMessage,
) -> (Result<(), ErrorCode>, Vec<ServerMessage>) {
    let id = connection.send(request).await.unwrap();
    let mut received = collect_until(connection, |message| {
        matches!(message, ServerMessage::Ack { request_id } if *request_id == id)
            || matches!(message, ServerMessage::Error { request_id, .. }
                if *request_id == Some(id))
    })
    .await;
    if let Some(ServerMessage::Error { error, .. }) = received.pop() {
        (Err(error), received)
    } else {
        (Ok(()), received)
    }
}

/// Le message témoin : `message_created` de ce texte.
pub fn created_text(text: &'static str) -> impl Fn(&ServerMessage) -> bool {
    move |message| {
        matches!(message, ServerMessage::MessageCreated { message }
            if message.body.as_str() == text)
    }
}

/// L'état complet mentionne-t-il ce canal (canaux, présences, non-lus) ?
pub fn snapshot_mentions(server: &ServerSnapshot, channel: ChannelId) -> bool {
    server.channels.iter().any(|known| known.id == channel)
        || server
            .voice_states
            .iter()
            .any(|state| state.channel_id == channel)
        || server
            .unread
            .iter()
            .any(|count| count.channel_id == channel)
        || server
            .shares
            .iter()
            .any(|share| share.channel_id == channel)
}

/// Ce message du serveur trahit-il l'existence de ce canal ?
pub fn mentions(message: &ServerMessage, channel: ChannelId) -> bool {
    match message {
        ServerMessage::MessageCreated { message } | ServerMessage::MessageEdited { message } => {
            message.channel_id == channel
        }
        ServerMessage::MessageDeleted { channel_id, .. }
        | ServerMessage::History { channel_id, .. }
        | ServerMessage::ReactionChanged { channel_id, .. }
        | ServerMessage::ReactionCleared { channel_id, .. }
        | ServerMessage::MessagePinned { channel_id, .. }
        | ServerMessage::MessageUnpinned { channel_id, .. }
        | ServerMessage::Pins { channel_id, .. }
        | ServerMessage::VoiceJoined { channel_id, .. }
        | ServerMessage::VoiceLeft { channel_id, .. }
        | ServerMessage::SelfVoiceChanged { channel_id, .. }
        | ServerMessage::SpeakingChanged { channel_id, .. }
        | ServerMessage::VoiceMoved { channel_id }
        | ServerMessage::ShareStopped { channel_id, .. } => *channel_id == channel,
        ServerMessage::ShareStarted { share } => share.channel_id == channel,
        ServerMessage::LayoutChanged { channels, .. } => {
            channels.iter().any(|known| known.id == channel)
        }
        ServerMessage::Welcome { server, .. } | ServerMessage::ViewRefreshed { server } => {
            snapshot_mentions(server, channel)
        }
        ServerMessage::SearchResults { messages, .. } => {
            messages.iter().any(|message| message.channel_id == channel)
        }
        // Réponse au seul demandeur, qui nomme le message et non le canal.
        ServerMessage::Reactors { .. } => false,
        ServerMessage::Hello { .. }
        | ServerMessage::Ack { .. }
        | ServerMessage::Error { .. }
        | ServerMessage::Disconnected { .. }
        | ServerMessage::UserConnected { .. }
        | ServerMessage::UserDisconnected { .. }
        | ServerMessage::RoleChanged { .. }
        | ServerMessage::ServerRenamed { .. }
        | ServerMessage::ServerAccessChanged { .. }
        | ServerMessage::DefaultBitrateChanged { .. }
        | ServerMessage::SdpOffer { .. }
        | ServerMessage::SdpAnswer { .. }
        | ServerMessage::IceCandidate { .. }
        | ServerMessage::VoiceTrack { .. }
        | ServerMessage::ServerMuteChanged { .. }
        | ServerMessage::ShareBitrateChanged { .. } => false,
        // Réponses aux seuls admins qui les demandent : un membre reçoit
        // `forbidden` (voir `config_requests.rs`).
        ServerMessage::Config { .. }
        | ServerMessage::ConfigPlan { .. }
        | ServerMessage::ConfigApplied { .. } => false,
    }
}

/// Ce message concerne-t-il ce message de chat (création, modification,
/// suppression) ?
pub fn about_message(message: &ServerMessage, id: MessageId) -> bool {
    let changed = matches!(message,
        ServerMessage::MessageCreated { message } | ServerMessage::MessageEdited { message }
            if message.id == id);
    let deleted = matches!(message,
        ServerMessage::MessageDeleted { message_id, .. } if *message_id == id);
    changed || deleted
}

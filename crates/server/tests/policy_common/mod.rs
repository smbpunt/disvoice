//! Tools for the history, unread and reserved channel tests: record
//! of everything a session receives up to a witness message, and search
//! for a trace of a channel in this record.

#![allow(dead_code)]

use disvoice_client_core::Connection;
use disvoice_protocol::{
    ChannelId, ChatMessage, ClientMessage, DirectEvent, ErrorCode, History, LinkPreviewEvent,
    MessageBody, MessageId, PlaybackEvent, PriorityEvent, ServerMessage, ServerSnapshot,
    SettingsEvent, SettingsScope, VideoEvent, Welcome,
};

use crate::support::EVENT_TIMEOUT;

/// Text of a message.
pub fn body(text: &str) -> MessageBody {
    MessageBody::new(text).unwrap()
}

/// Channel of this name in the welcome.
pub fn channel_named(connection: &Connection, name: &str) -> ChannelId {
    connection
        .welcome()
        .server
        .channels
        .iter()
        .find(|channel| channel.name.as_str() == name)
        .unwrap_or_else(|| panic!("channel {name} missing"))
        .id
}

/// Sends a message and returns its broadcast version (received by the author).
pub async fn post(connection: &mut Connection, channel: ChannelId, text: &str) -> ChatMessage {
    connection.send_message(channel, body(text)).await.unwrap();
    let wanted = |message: &ServerMessage| {
        matches!(message, ServerMessage::MessageCreated { message }
            if message.channel_id == channel && message.content.as_text().unwrap().body_text() == text)
    };
    match collect_until(connection, wanted).await.pop() {
        Some(ServerMessage::MessageCreated { message }) => message,
        other => unreachable!("{other:?}"),
    }
}

/// All the messages received up to the first that satisfies `last`, included.
pub async fn collect_until<F>(connection: &mut Connection, last: F) -> Vec<ServerMessage>
where
    F: Fn(&ServerMessage) -> bool,
{
    let collecting = async {
        let mut received = Vec::new();
        loop {
            let message = connection.next_message().await.expect("server message");
            let done = last(&message);
            received.push(message);
            if done {
                return received;
            }
        }
    };
    tokio::time::timeout(EVENT_TIMEOUT, collecting)
        .await
        .expect("witness message expected within the delay")
}

/// Sends a raw request and waits for its response; also returns the other
/// messages received while waiting, to examine them.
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

/// The witness message: `message_created` of this text.
pub fn created_text(text: &'static str) -> impl Fn(&ServerMessage) -> bool {
    move |message| {
        matches!(message, ServerMessage::MessageCreated { message }
            if message.content.as_text().unwrap().body_text() == text)
    }
}

/// Does the full state mention this channel (channels, presences, unread counts)?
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
        || server
            .webcams
            .iter()
            .any(|webcam| webcam.channel_id == channel)
        || server
            .playbacks
            .iter()
            .any(|playback| playback.channel_id == channel)
}

/// Does this server message betray the existence of this channel?
pub fn mentions(message: &ServerMessage, channel: ChannelId) -> bool {
    match message {
        ServerMessage::MessageCreated { message } | ServerMessage::MessageEdited { message } => {
            message.channel_id == channel
        }
        ServerMessage::MessageDeleted { channel_id, .. }
        | ServerMessage::History(History { channel_id, .. })
        | ServerMessage::ReactionChanged { channel_id, .. }
        | ServerMessage::ReactionCleared { channel_id, .. }
        | ServerMessage::MessagePinned { channel_id, .. }
        | ServerMessage::MessageUnpinned { channel_id, .. }
        | ServerMessage::Pins { channel_id, .. }
        | ServerMessage::VoiceJoined { channel_id, .. }
        | ServerMessage::VoiceLeft { channel_id, .. }
        | ServerMessage::SelfVoiceChanged { channel_id, .. }
        | ServerMessage::SpeechRightChanged { channel_id, .. }
        | ServerMessage::SpeakingChanged { channel_id, .. }
        | ServerMessage::VoiceMoved { channel_id }
        | ServerMessage::ShareStopped { channel_id, .. } => *channel_id == channel,
        ServerMessage::ShareStarted { share } => share.channel_id == channel,
        ServerMessage::LayoutChanged { channels, .. } => {
            channels.iter().any(|known| known.id == channel)
        }
        ServerMessage::Welcome(Welcome { server, .. }) | ServerMessage::ViewRefreshed { server } => {
            snapshot_mentions(server, channel)
        }
        ServerMessage::SearchResults { messages, .. } => {
            messages.iter().any(|message| message.channel_id == channel)
        }
        // Response to the requester alone, which names the message and not the channel.
        ServerMessage::Reactors { .. } => false,
        ServerMessage::Hello { .. }
        | ServerMessage::Ack { .. }
        | ServerMessage::Error { .. }
        | ServerMessage::Disconnected { .. }
        | ServerMessage::UserConnected { .. }
        | ServerMessage::UserDisconnected { .. }
        | ServerMessage::Roles(_)
        | ServerMessage::ServerRenamed { .. }
        | ServerMessage::ServerAccessChanged { .. }
        | ServerMessage::Settings(SettingsEvent::SettingsChanged)
        | ServerMessage::SdpOffer { .. }
        | ServerMessage::SdpAnswer { .. }
        | ServerMessage::IceCandidate { .. }
        | ServerMessage::VoiceTrack { .. }
        | ServerMessage::ServerMuteChanged { .. }
        // Protocol 8: profiles name no channel.
        | ServerMessage::Profile(_) => false,
        ServerMessage::Settings(SettingsEvent::AccessExplained { channel_id, .. }) => {
            *channel_id == channel
        }
        ServerMessage::Settings(SettingsEvent::Settings { scope, .. }) => {
            *scope == SettingsScope::Channel { channel_id: channel }
        }
        ServerMessage::Direct(event) => direct_mentions(event, channel),
        ServerMessage::LinkPreview(
            LinkPreviewEvent::LinkPreviewAdded { channel_id, .. }
            | LinkPreviewEvent::LinkPreviewRemoved { channel_id, .. }
            | LinkPreviewEvent::LinkPreviewModerated { channel_id, .. },
        ) => *channel_id == channel,
        ServerMessage::Priority(PriorityEvent::PrioritySpeakerChanged { channel_id, .. }) => {
            *channel_id == channel
        }
        ServerMessage::Video(event) => video_mentions(event, channel),
        ServerMessage::Playback(event) => playback_mentions(event, channel),
        // About the whole server.
        ServerMessage::Priority(PriorityEvent::PriorityAttenuationChanged { .. })
        | ServerMessage::Theme(_) => false,
        // To the admins, about the whole server.
        ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewSettings(_))
        | ServerMessage::Members(_) => false,
        // Responses to the admins alone who request them: a member receives
        // `forbidden` (see `config_requests.rs`).
        ServerMessage::Config(_)
        // Protocol 6 (files, GIFs, storage): not followed yet.
        | ServerMessage::UploadReady { .. }
        | ServerMessage::Gifs { .. }
        | ServerMessage::FileLimitsChanged { .. }
        | ServerMessage::GifLibraryChanged { .. }
        | ServerMessage::Storage { .. }
        | ServerMessage::CleanupPlan { .. }
        | ServerMessage::CleanupApplied { .. }
        | ServerMessage::HistoryReset { .. }
        | ServerMessage::StorageAlert { .. } => false,
    }
}

/// Same question for a message of protocol 12.
fn video_mentions(event: &VideoEvent, channel: ChannelId) -> bool {
    match event {
        VideoEvent::ShareUpdated { share } => share.channel_id == channel,
        VideoEvent::WebcamStarted { channel_id, .. }
        | VideoEvent::WebcamStopped { channel_id, .. } => *channel_id == channel,
        // To the sender, the viewer, the sharer and the admins; name a
        // video or a user, not a channel.
        VideoEvent::VideoVersionsWanted { .. }
        | VideoEvent::VideoViewsServed { .. }
        | VideoEvent::ShareWatchers { .. }
        | VideoEvent::VideoLimitsChanged { .. } => false,
    }
}

/// Same question for a message of protocol 14.
fn playback_mentions(event: &PlaybackEvent, channel: ChannelId) -> bool {
    match event {
        PlaybackEvent::PlaybackChanged { channel_id, .. }
        | PlaybackEvent::PlaybackQueueChanged { channel_id, .. }
        | PlaybackEvent::PlaybackStopped { channel_id, .. } => *channel_id == channel,
        // To the requester alone, or to the admins about the whole server.
        PlaybackEvent::PlaybackQueued { .. }
        | PlaybackEvent::PlaybackFailed { .. }
        | PlaybackEvent::PlaybackSearchResults { .. }
        | PlaybackEvent::PlaybackStatus { .. } => false,
    }
}

/// Same question for a message of protocol 9: a conversation is designated
/// by a `ChannelId`.
fn direct_mentions(event: &DirectEvent, channel: ChannelId) -> bool {
    match event {
        DirectEvent::Conversation { conversation, .. }
        | DirectEvent::ConversationOpened { conversation } => {
            conversation.parts().channel_id == channel
        }
        DirectEvent::Conversations { conversations, .. } => conversations
            .as_slice()
            .iter()
            .any(|conversation| conversation.parts().channel_id == channel),
        DirectEvent::ConversationUpdated(update) => update.parts().channel_id == channel,
        DirectEvent::ConversationClosed { channel_id }
        | DirectEvent::Typing { channel_id, .. }
        | DirectEvent::ReadReceipt { channel_id, .. } => *channel_id == channel,
        DirectEvent::BlockedUsers { .. }
        | DirectEvent::Members { .. }
        | DirectEvent::ServerPhotoChanged { .. }
        | DirectEvent::ServerFeaturesChanged { .. } => false,
    }
}

/// Does this message concern this chat message (creation, edit,
/// deletion)?
pub fn about_message(message: &ServerMessage, id: MessageId) -> bool {
    let changed = matches!(message,
        ServerMessage::MessageCreated { message } | ServerMessage::MessageEdited { message }
            if message.id == id);
    let deleted = matches!(message,
        ServerMessage::MessageDeleted { message_id, .. } if *message_id == id);
    changed || deleted
}

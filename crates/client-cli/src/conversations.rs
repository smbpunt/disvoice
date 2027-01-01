//! What the command line keeps of the conversations: nothing (F330,
//! F371). It prints only what concerns the channels of the layout: a
//! message, an event or a count of a conversation never reaches its
//! output, even for a participant. Nor does it print a link preview
//! (F383): a message loses its preview, and the events of a preview are
//! dropped, as is the start or end of a priority speaker.

use disvoice_protocol::{
    ChannelId, ChannelInfo, ChatMessage, DirectEvent, DirectPeers, History, LinkPreviewEvent,
    PriorityEvent, ServerMessage, ServerSnapshot,
};

/// Is `channel` among the channels of `layout`?
pub(crate) fn in_layout(layout: &[ChannelInfo], channel: ChannelId) -> bool {
    layout.iter().any(|info| info.id == channel)
}

/// `message` as the command line may print it, `layout` being the
/// channels known once it is applied; `None` when it concerns a
/// conversation.
pub(crate) fn shown(mut message: ServerMessage, layout: &[ChannelInfo]) -> Option<ServerMessage> {
    keep(&mut message, layout).then_some(message)
}

/// Whether `message` may be printed, once stripped of what it says of the
/// conversations. An exhaustive table of the protocol (no `_ =>`, so a
/// new message is a compile error here): its length is that of the
/// protocol, not logic to split.
fn keep(message: &mut ServerMessage, layout: &[ChannelInfo]) -> bool {
    match message {
        // Read by the connection, never printed; it carries the blocked
        // members and the policy of direct messages.
        ServerMessage::Welcome(_) => false,
        ServerMessage::ViewRefreshed { server } => {
            without_conversations(server);
            true
        }
        ServerMessage::SearchResults { messages, .. } => {
            messages.retain(|found| in_layout(layout, found.channel_id));
            messages.iter_mut().for_each(without_preview);
            true
        }
        ServerMessage::MessageCreated { message } | ServerMessage::MessageEdited { message } => {
            without_preview(message);
            in_layout(layout, message.channel_id)
        }
        ServerMessage::History(History {
            channel_id,
            messages,
            ..
        })
        | ServerMessage::Pins {
            channel_id,
            messages,
            ..
        } => {
            messages.iter_mut().for_each(without_preview);
            in_layout(layout, *channel_id)
        }
        ServerMessage::MessageDeleted { channel_id, .. }
        | ServerMessage::ReactionChanged { channel_id, .. }
        | ServerMessage::ReactionCleared { channel_id, .. }
        | ServerMessage::MessagePinned { channel_id, .. }
        | ServerMessage::MessageUnpinned { channel_id, .. }
        | ServerMessage::HistoryReset { channel_id } => in_layout(layout, *channel_id),
        // No channel to check, and never asked by the command line.
        ServerMessage::Reactors { .. } => false,
        ServerMessage::Direct(event) => kept_direct(event),
        ServerMessage::LinkPreview(event) => kept_link_preview(event),
        ServerMessage::Hello { .. }
        | ServerMessage::Ack { .. }
        | ServerMessage::Error { .. }
        | ServerMessage::Disconnected { .. }
        | ServerMessage::UserConnected { .. }
        | ServerMessage::UserDisconnected { .. }
        | ServerMessage::Roles(_)
        | ServerMessage::ServerRenamed { .. }
        | ServerMessage::ServerAccessChanged { .. }
        | ServerMessage::Settings(_)
        | ServerMessage::LayoutChanged { .. }
        | ServerMessage::VoiceJoined { .. }
        | ServerMessage::VoiceLeft { .. }
        | ServerMessage::SelfVoiceChanged { .. }
        | ServerMessage::SpeechRightChanged { .. }
        | ServerMessage::SdpOffer { .. }
        | ServerMessage::SdpAnswer { .. }
        | ServerMessage::IceCandidate { .. }
        | ServerMessage::VoiceTrack { .. }
        | ServerMessage::SpeakingChanged { .. }
        | ServerMessage::ServerMuteChanged { .. }
        | ServerMessage::VoiceMoved { .. }
        | ServerMessage::ShareStarted { .. }
        | ServerMessage::ShareStopped { .. }
        | ServerMessage::Video(_)
        | ServerMessage::UploadReady { .. }
        | ServerMessage::Gifs(_)
        | ServerMessage::FileLimitsChanged { .. }
        | ServerMessage::GifLibraryChanged { .. }
        // Totals only (F369).
        | ServerMessage::Storage(_)
        | ServerMessage::CleanupPlan(_)
        | ServerMessage::CleanupApplied(_)
        | ServerMessage::StorageAlert { .. }
        | ServerMessage::Config(_)
        // The theme of the server, seen by everyone (F506).
        | ServerMessage::Theme(_)
        // Music and videos of the voice channels, never of a conversation.
        | ServerMessage::Playback(_)
        | ServerMessage::Members(_)
        | ServerMessage::Profile(_) => true,
        ServerMessage::Priority(event) => kept_priority(event),
    }
}

/// Events of protocol 9: those of a conversation are dropped, those of
/// the server and of the members are kept.
fn kept_direct(event: &DirectEvent) -> bool {
    match event {
        DirectEvent::Conversation { .. }
        | DirectEvent::Conversations { .. }
        | DirectEvent::ConversationOpened { .. }
        | DirectEvent::ConversationUpdated(_)
        | DirectEvent::ConversationClosed { .. }
        | DirectEvent::Typing { .. }
        | DirectEvent::ReadReceipt { .. } => false,
        DirectEvent::BlockedUsers { .. }
        | DirectEvent::Members { .. }
        | DirectEvent::ServerPhotoChanged { .. }
        | DirectEvent::ServerFeaturesChanged { .. } => true,
    }
}

/// Events of protocol 10: the command line shows no preview (F383), of
/// a channel or of a conversation; the settings hold no preview and
/// concern the whole server.
fn kept_link_preview(event: &LinkPreviewEvent) -> bool {
    match event {
        LinkPreviewEvent::LinkPreviewAdded { .. }
        | LinkPreviewEvent::LinkPreviewRemoved { .. }
        | LinkPreviewEvent::LinkPreviewModerated { .. } => false,
        LinkPreviewEvent::LinkPreviewSettings(_) => true,
    }
}

/// Events of protocol 11: the command line does not follow the priority
/// speakers; the attenuation is a setting of the server, printed like the
/// others.
fn kept_priority(event: &PriorityEvent) -> bool {
    match event {
        PriorityEvent::PrioritySpeakerChanged { .. } => false,
        PriorityEvent::PriorityAttenuationChanged { .. } => true,
    }
}

/// `message` as the command line prints it: without its preview (F383).
fn without_preview(message: &mut ChatMessage) {
    message.link_preview = None;
}

/// Unread counts of the layout only, no peer of direct messages.
fn without_conversations(server: &mut ServerSnapshot) {
    let channels = &server.channels;
    server
        .unread
        .retain(|unread| in_layout(channels, unread.channel_id));
    server.direct_peers = DirectPeers::default();
}

#[cfg(test)]
#[path = "conversations_tests.rs"]
pub(crate) mod tests;

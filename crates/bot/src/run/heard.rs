//! What a server message means for the bot's conversation: an exhaustive
//! table of the protocol.

use disvoice_protocol::{
    ChannelId, ChatMessage, MessageContent, MessageId, Nickname, ProfileEvent, ServerMessage,
    SettingsEvent, UserId,
};

/// What a server message means for the bot's conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Heard {
    /// A message was posted, in any channel (filtered afterwards).
    Created(ChatMessage),
    /// A message was edited.
    Edited(ChatMessage),
    /// A message was deleted.
    Deleted(ChannelId, MessageId),
    /// A channel was emptied (`history_reset`).
    Reset(ChannelId),
    /// A member was renamed (`nickname_changed`).
    Renamed(UserId, Nickname),
    /// The channels or their settings changed: the bot's channel is checked
    /// again.
    Layout,
    /// Nothing for the bot.
    Ignored,
}

/// Sorts a server message. An exhaustive table of the protocol (no
/// `_ =>`, so a new message is a compile error here): its length is that
/// of the protocol, not logic to split.
pub(crate) fn heard_event(message: ServerMessage) -> Heard {
    match message {
        // The bot ignores the note of a playback (F540): its title comes from
        // YouTube, not from an admin.
        ServerMessage::MessageCreated { message } => match message.content {
            MessageContent::Text(_) => Heard::Created(message),
            MessageContent::Playback(_) | MessageContent::Unknown => Heard::Ignored,
        },
        ServerMessage::MessageEdited { message } => match message.content {
            MessageContent::Text(_) => Heard::Edited(message),
            MessageContent::Playback(_) | MessageContent::Unknown => Heard::Ignored,
        },
        ServerMessage::MessageDeleted {
            channel_id,
            message_id,
        } => Heard::Deleted(channel_id, message_id),
        ServerMessage::HistoryReset { channel_id } => Heard::Reset(channel_id),
        ServerMessage::Profile(ProfileEvent::NicknameChanged { user_id, nickname }) => {
            Heard::Renamed(user_id, nickname)
        }
        ServerMessage::LayoutChanged { .. }
        | ServerMessage::ViewRefreshed { .. }
        | ServerMessage::Settings(SettingsEvent::SettingsChanged) => Heard::Layout,
        ServerMessage::Hello { .. }
        | ServerMessage::Welcome { .. }
        | ServerMessage::Ack { .. }
        | ServerMessage::Error { .. }
        | ServerMessage::Disconnected { .. }
        | ServerMessage::UserConnected { .. }
        | ServerMessage::UserDisconnected { .. }
        | ServerMessage::Roles(_)
        | ServerMessage::ServerRenamed { .. }
        | ServerMessage::ServerAccessChanged { .. }
        // Read by `Session::channel_settings`, which asked for them.
        | ServerMessage::Settings(
            SettingsEvent::Settings { .. } | SettingsEvent::AccessExplained { .. },
        )
        | ServerMessage::VoiceJoined { .. }
        | ServerMessage::VoiceLeft { .. }
        | ServerMessage::SelfVoiceChanged { .. }
        | ServerMessage::SpeechRightChanged { .. }
        | ServerMessage::SdpOffer { .. }
        | ServerMessage::SdpAnswer { .. }
        | ServerMessage::IceCandidate { .. }
        | ServerMessage::VoiceTrack { .. }
        | ServerMessage::SpeakingChanged { .. }
        | ServerMessage::History(_)
        // The bot reads only messages, as plain text: reactions,
        // pins and search do not concern it.
        | ServerMessage::ReactionChanged { .. }
        | ServerMessage::ReactionCleared { .. }
        | ServerMessage::Reactors { .. }
        | ServerMessage::MessagePinned { .. }
        | ServerMessage::MessageUnpinned { .. }
        | ServerMessage::Pins { .. }
        | ServerMessage::SearchResults { .. }
        | ServerMessage::Config(_)
        // Protocol 6: the bot neither sends nor downloads a file
        // (F261); storage answers are read by the tools.
        | ServerMessage::UploadReady { .. }
        | ServerMessage::Gifs { .. }
        | ServerMessage::FileLimitsChanged { .. }
        | ServerMessage::GifLibraryChanged { .. }
        | ServerMessage::Storage { .. }
        | ServerMessage::CleanupPlan { .. }
        | ServerMessage::CleanupApplied { .. }
        | ServerMessage::StorageAlert { .. }
        | ServerMessage::Profile(
            ProfileEvent::StatusChanged { .. }
            | ProfileEvent::ProfileChanged { .. }
            | ProfileEvent::ProfileModerated { .. }
            | ProfileEvent::AvatarChanged { .. }
            | ProfileEvent::Profile { .. }
            | ProfileEvent::ProfileFeaturesChanged { .. }
            | ProfileEvent::MemberCountChanged { .. },
        )
        // Protocol 9: the bot reads no direct message.
        | ServerMessage::Direct(_)
        // Protocol 10: a link preview is never given to the model (F383).
        | ServerMessage::LinkPreview(_)
        // Protocol 11: the bot does not follow the priority speakers.
        | ServerMessage::Priority(_)
        // Protocol 12: nor the videos and their limits.
        | ServerMessage::Video(_)
        // Protocol 13: nor the theme of the server, which only colors.
        | ServerMessage::Theme(_)
        // Protocol 14: nor what the voice channels play.
        | ServerMessage::Playback(_)
        | ServerMessage::Members(_)
        | ServerMessage::ServerMuteChanged { .. }
        | ServerMessage::VoiceMoved { .. }
        | ServerMessage::ShareStarted { .. }
        | ServerMessage::ShareStopped { .. } => Heard::Ignored,
    }
}

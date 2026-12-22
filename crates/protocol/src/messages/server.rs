//! Messages sent by the server.

use serde::{Deserialize, Serialize};

use crate::error::ErrorCode;
use crate::messages::direct_events::DirectEvent;
use crate::messages::link_preview::LinkPreviewEvent;
use crate::messages::priority::PriorityEvent;
use crate::messages::storage::{CleanupReport, StorageReport};
use crate::messages::{gifs::GifPage, profile_events::ProfileEvent, welcome::Welcome};
use crate::types::binary::{Challenge, ConfigRevision};
use crate::types::chat::{MessageReaction, ReactionChange, ReactionCount, Reactor};
use crate::types::config::{ConfigChange, ConfigText};
use crate::types::emoji::Emoji;
use crate::types::files::FileLimits;
use crate::types::gifs::GifLibraryState;
use crate::types::ids::{ChannelId, MessageId, UploadId, UserId};
use crate::types::model::{
    CategoryInfo, ChannelInfo, ChatMessage, DisconnectReason, HistoryState, OnlineUser, Role,
    ServerAccess, ServerSnapshot, SpeakingState,
};
use crate::types::share::{ShareInfo, ShareStopReason, VideoBitrate};
use crate::types::storage::StorageAlert;
use crate::types::text::{IceCandidateLine, MediaId, ServerName, SessionDescription};
use crate::types::values::{Bitrate, RequestId};
use crate::types::voice::{MediaSession, SelfVoice, ServerMute, VoiceJoinReason, VoiceLeaveReason};

/// Message from the server to the client, tagged by the `type` field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    // --- Connection ---
    /// First message after the WebSocket opens: the challenge to sign.
    Hello {
        /// Protocol version of the server.
        protocol_version: u32,
        /// Name of the server.
        server_name: ServerName,
        /// Public or password-protected.
        access: ServerAccess,
        /// Random challenge, specific to this connection.
        challenge: Challenge,
    },
    /// Authentication succeeded: identity, role and full state of the server.
    Welcome(Welcome),
    /// Request succeeded. Sent for every request accepted after `welcome`;
    /// the events it triggers may arrive before or after.
    Ack {
        /// Accepted request.
        request_id: RequestId,
    },
    /// Error, in answer to a request or spontaneous (`request_id` null).
    Error {
        /// Request concerned, if the error answers one.
        request_id: Option<RequestId>,
        /// Kind of the error.
        error: ErrorCode,
    },
    /// The server is about to close the connection.
    Disconnected {
        /// Reason for the closure.
        reason: DisconnectReason,
    },

    // --- Users and server ---
    /// A user just connected, or became visible to the session (F286).
    UserConnected {
        /// Connected user.
        user: OnlineUser,
    },
    /// A user disconnected, or is no longer visible to the session (F286).
    UserDisconnected {
        /// User who left.
        user_id: UserId,
    },
    /// A user's role changed (promotion, demotion, admin token).
    RoleChanged {
        /// User concerned.
        user_id: UserId,
        /// New role.
        role: Role,
    },
    /// The server was renamed.
    ServerRenamed {
        /// New name.
        name: ServerName,
    },
    /// The server became public or protected.
    ServerAccessChanged {
        /// New access.
        access: ServerAccess,
    },
    /// The default bitrate of new voice channels changed.
    DefaultBitrateChanged {
        /// New default bitrate.
        bitrate: Bitrate,
    },
    /// What the session is allowed to see changed (role, channel given back
    /// to everyone): full state that replaces the local state, unread
    /// included.
    ViewRefreshed {
        /// State of the server as seen by the session.
        server: ServerSnapshot,
    },

    // --- Categories and channels ---
    /// New complete layout of categories and channels, sent after every
    /// creation, modification, move or deletion.
    LayoutChanged {
        /// Categories, in position order.
        categories: Vec<CategoryInfo>,
        /// Channels, sorted by category then position.
        channels: Vec<ChannelInfo>,
    },

    // --- Voice ---
    /// A user joined a voice channel (F12), sent to those who see the
    /// channel.
    VoiceJoined {
        /// User.
        user_id: UserId,
        /// Channel joined.
        channel_id: ChannelId,
        /// Microphone muted or not by an admin (F109).
        server_mute: ServerMute,
        /// Microphone and headset chosen by the user (F140).
        self_voice: SelfVoice,
        /// Voluntary arrival or move by an admin (F136).
        reason: VoiceJoinReason,
    },
    /// A user left a voice channel (F12), sent to those who see the
    /// channel.
    VoiceLeft {
        /// User.
        user_id: UserId,
        /// Channel left.
        channel_id: ChannelId,
        /// Reason for leaving (F136).
        reason: VoiceLeaveReason,
    },
    /// A user in voice changed their microphone/headset state (F140), sent
    /// to those who see the channel.
    SelfVoiceChanged {
        /// User.
        user_id: UserId,
        /// Voice channel they are in.
        channel_id: ChannelId,
        /// New state.
        state: SelfVoice,
    },
    /// SDP offer from the server (renegotiation after tracks are added or removed).
    SdpOffer {
        /// Targeted session.
        session: MediaSession,
        /// Session description.
        sdp: SessionDescription,
    },
    /// SDP answer from the server to the client's offer.
    SdpAnswer {
        /// Targeted session.
        session: MediaSession,
        /// Session description.
        sdp: SessionDescription,
    },
    /// ICE candidate of the server.
    IceCandidate {
        /// Targeted session.
        session: MediaSession,
        /// Candidate line.
        candidate: IceCandidateLine,
    },
    /// The audio track `mid` carries the voice of this user.
    VoiceTrack {
        /// Sending user.
        user_id: UserId,
        /// Media identifier of the track in the WebRTC session.
        mid: MediaId,
    },
    /// A user starts or stops speaking (F25), to those who see the channel.
    SpeakingChanged {
        /// User.
        user_id: UserId,
        /// Voice channel where they speak.
        channel_id: ChannelId,
        /// New state.
        state: SpeakingState,
    },

    // --- Voice moderation (F108 to F111) ---
    /// A user's microphone was muted or restored by an admin, sent to
    /// everyone (target included).
    ServerMuteChanged {
        /// User concerned.
        user_id: UserId,
        /// Muted or restored.
        state: ServerMute,
    },
    /// An admin just moved the session to this voice channel: its voice
    /// WebRTC session is closed, to be reopened by `sdp_offer`.
    VoiceMoved {
        /// Destination voice channel.
        channel_id: ChannelId,
    },

    // --- Screen sharing (F117 to F125) ---
    /// A share starts, sent to those who see the channel.
    ShareStarted {
        /// Announced share.
        share: ShareInfo,
    },
    /// A share stops, sent to those who see the channel.
    ShareStopped {
        /// Sharer.
        user_id: UserId,
        /// Voice channel of the share.
        channel_id: ChannelId,
        /// Reason for stopping.
        reason: ShareStopReason,
    },
    /// The bitrate cap of a share changed, sent to everyone.
    ShareBitrateChanged {
        /// New cap.
        max_bitrate: VideoBitrate,
    },

    // --- Chat ---
    /// New message (F35), sent to everyone, author included.
    MessageCreated {
        /// Created message.
        message: ChatMessage,
    },
    /// Message edited (F33), sent to everyone.
    MessageEdited {
        /// Message in its new version.
        message: ChatMessage,
    },
    /// Message deleted (F33, F34), sent to everyone.
    MessageDeleted {
        /// Channel of the message.
        channel_id: ChannelId,
        /// Deleted message.
        message_id: MessageId,
    },
    /// History page in answer to `fetch_history` (F32, F214), to the
    /// requester only.
    History {
        /// Channel concerned.
        channel_id: ChannelId,
        /// At most 50, newest first, and fewer beyond `MAX_PAGE_BYTES`.
        messages: Vec<ChatMessage>,
        /// Are there older messages left?
        older: HistoryState,
        /// Are there more recent messages left?
        newer: HistoryState,
        /// Reactions of the messages of the page, as seen by the requester;
        /// for a message, by the oldest reaction still present.
        reactions: Vec<MessageReaction>,
    },
    /// A reaction was added or removed (F206), sent to those who can read
    /// the message.
    ReactionChanged {
        /// Channel of the message.
        channel_id: ChannelId,
        /// Message.
        message_id: MessageId,
        /// Emoji.
        emoji: Emoji,
        /// Who reacted or removed their reaction.
        user_id: UserId,
        /// Addition or removal.
        change: ReactionChange,
        /// New count; 0: the badge disappears.
        count: ReactionCount,
    },
    /// An admin removed this emoji from the message, for everyone (F210).
    ReactionCleared {
        /// Channel of the message.
        channel_id: ChannelId,
        /// Message.
        message_id: MessageId,
        /// Removed emoji.
        emoji: Emoji,
    },
    /// Who reacted, right after the `ack` of `fetch_reactors` (F208).
    Reactors {
        /// Message.
        message_id: MessageId,
        /// Emoji.
        emoji: Emoji,
        /// At most the first 50 to have reacted.
        users: Vec<Reactor>,
        /// Total number of people.
        total: ReactionCount,
    },
    /// A message was pinned (F219), sent to those who can read it.
    MessagePinned {
        /// Channel of the message.
        channel_id: ChannelId,
        /// Message.
        message_id: MessageId,
    },
    /// A message was unpinned, sent to those who can read it.
    MessageUnpinned {
        /// Channel of the message.
        channel_id: ChannelId,
        /// Message.
        message_id: MessageId,
    },
    /// Page of pinned messages, right after the `ack` of `fetch_pins` (F218).
    Pins {
        /// Channel concerned.
        channel_id: ChannelId,
        /// Readable pinned messages, from most recent to oldest.
        messages: Vec<ChatMessage>,
        /// Are there older pinned messages left?
        state: HistoryState,
    },
    /// Search results, right after the `ack` of `search_messages` (F222).
    SearchResults {
        /// At most 25 messages, from most recent to oldest.
        messages: Vec<ChatMessage>,
        /// Are there older results left?
        state: HistoryState,
    },

    // --- Files, GIF library and storage (F233 to F260) ---
    /// The upload is accepted, right after the `ack` of `begin_upload`: the
    /// client can send the bytes over HTTP.
    UploadReady {
        /// Answered request.
        request_id: RequestId,
        /// Upload.
        upload_id: UploadId,
    },
    /// Page of GIFs, right after the `ack` of `fetch_gifs`.
    Gifs(GifPage),
    /// The limits of the files changed, sent to everyone.
    FileLimitsChanged {
        /// New limits.
        limits: FileLimits,
    },
    /// The GIF library was enabled or disabled, sent to everyone.
    GifLibraryChanged {
        /// New state.
        state: GifLibraryState,
    },
    /// View of the storage, right after the `ack` of `fetch_storage`.
    Storage(StorageReport),
    /// What a cleanup would remove, in answer to `plan_cleanup`.
    CleanupPlan(CleanupReport),
    /// What a cleanup removed, in answer to `apply_cleanup`.
    CleanupApplied(CleanupReport),
    /// Many messages or files of the channel were removed: the client
    /// reloads what it shows of it, pinned and results included.
    HistoryReset {
        /// Channel.
        channel_id: ChannelId,
    },
    /// The storage alert changed, sent to connected admins (F260).
    StorageAlert {
        /// New alert.
        alert: StorageAlert,
    },

    // --- Configuration (to the requester only) ---
    /// Current configuration, in answer to `get_config` (F87).
    Config {
        /// Same TOML as the server's file.
        toml: ConfigText,
        /// Revision of the described state.
        revision: ConfigRevision,
    },
    /// Plan of a TOML, in answer to `plan_config`; nothing is modified (F88).
    ConfigPlan {
        /// Current revision, which the plan applies to.
        revision: ConfigRevision,
        /// Changes, in order of application.
        changes: Vec<ConfigChange>,
    },
    /// Configuration applied, in answer to `apply_config` (F89).
    ConfigApplied {
        /// New revision.
        revision: ConfigRevision,
        /// Applied changes.
        changes: Vec<ConfigChange>,
    },

    /// Messages of protocol 8 (F277 to F314); in JSON, tagged by `type`.
    #[serde(untagged)]
    Profile(ProfileEvent),
    /// Messages of protocol 9 (F315 to F366); in JSON, tagged by `type`.
    #[serde(untagged)]
    Direct(DirectEvent),
    /// Messages of protocol 10 (F381 to F428); in JSON, tagged by `type`.
    #[serde(untagged)]
    LinkPreview(LinkPreviewEvent),
    /// Messages of protocol 11 (F429 to F441); in JSON, tagged by `type`.
    #[serde(untagged)]
    Priority(PriorityEvent),
}

//! Messages sent by the client.

use serde::{Deserialize, Serialize};

use crate::messages::config_requests::ConfigRequest;
use crate::messages::direct_requests::DirectRequest;
use crate::messages::file_requests::FileRequest;
use crate::messages::link_preview::LinkPreviewRequest;
use crate::messages::priority::PriorityRequest;
use crate::messages::profile_requests::ProfileRequest;
use crate::messages::video::VideoRequest;
use crate::types::binary::{AdminToken, PublicKey, Signature};
use crate::types::chat::{HistoryAnchor, SearchScope};
use crate::types::content::OutgoingContent;
use crate::types::emoji::Emoji;
use crate::types::ids::{CategoryId, ChannelId, MessageId, UserId};
use crate::types::model::{
    ChannelAudience, ChannelFormatting, ChannelType, HistoryMode, Role, SpeakingState,
};
use crate::types::profile::Status;
use crate::types::share::{ShareAudio, SharePolicy, ShareSource};
use crate::types::text::{
    CategoryName, ChannelName, IceCandidateLine, MessageBody, Nickname, SearchQuery, ServerName,
    ServerPassword, SessionDescription,
};
use crate::types::tracks::OfferSession;
use crate::types::upload::FileIds;
use crate::types::values::{BanDuration, Bitrate, Position};
use crate::types::voice::{MediaSession, SelfVoice, ServerMute};

/// Message from the client to the server, tagged by the `type` field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    // --- Connection ---
    /// Answer to the `hello` challenge: first and only message accepted
    /// before authentication.
    Auth {
        /// Protocol version of the client.
        protocol_version: u32,
        /// Public key of the identity (F02).
        public_key: PublicKey,
        /// Requested nickname (unique on the server, F04): only used at
        /// the first connection of the identity (F279).
        nickname: Nickname,
        /// Server password; `null` or absent for a public server.
        #[serde(default)]
        password: Option<ServerPassword>,
        /// Ed25519 signature of `auth_payload(challenge)`.
        signature: Signature,
        /// Status of the session from its opening (F287).
        status: Status,
    },
    /// Entry of the first-start admin token (F42).
    RedeemAdminToken {
        /// Token displayed in the server logs.
        token: AdminToken,
    },

    // --- Categories and channels (admins, F13) ---
    /// Creates a category in last position.
    CreateCategory {
        /// Name of the category.
        name: CategoryName,
    },
    /// Renames a category.
    RenameCategory {
        /// Targeted category.
        category_id: CategoryId,
        /// New name.
        name: CategoryName,
    },
    /// Moves a category to a new position.
    MoveCategory {
        /// Targeted category.
        category_id: CategoryId,
        /// New position (bounded by the number of categories).
        position: Position,
    },
    /// Deletes a category; its channels move outside any category.
    DeleteCategory {
        /// Targeted category.
        category_id: CategoryId,
    },
    /// Creates a channel in last position of its category.
    CreateChannel {
        /// Parent category; `null` for outside any category.
        category_id: Option<CategoryId>,
        /// Name of the channel.
        name: ChannelName,
        /// Voice or text; a voice channel takes the default bitrate.
        channel_type: ChannelType,
    },
    /// Renames a channel.
    RenameChannel {
        /// Targeted channel.
        channel_id: ChannelId,
        /// New name.
        name: ChannelName,
    },
    /// Moves a channel, possibly into another category.
    MoveChannel {
        /// Targeted channel.
        channel_id: ChannelId,
        /// Destination category; `null` for outside any category.
        category_id: Option<CategoryId>,
        /// Position in the destination category.
        position: Position,
    },
    /// Deletes a channel and its history.
    DeleteChannel {
        /// Targeted channel.
        channel_id: ChannelId,
    },
    /// Sets the audio bitrate of a voice channel (F26).
    SetChannelBitrate {
        /// Targeted voice channel.
        channel_id: ChannelId,
        /// New bitrate.
        bitrate: Bitrate,
    },
    /// Sets the history of a channel (F53, F57).
    SetChannelHistory {
        /// Targeted channel.
        channel_id: ChannelId,
        /// New setting.
        history: HistoryMode,
    },
    /// Restricts a channel to admins or gives it back to everyone (F73).
    SetChannelAudience {
        /// Targeted channel.
        channel_id: ChannelId,
        /// New setting.
        audience: ChannelAudience,
    },
    /// Sets the right to share one's screen in a voice channel (F119).
    SetChannelShare {
        /// Targeted voice channel.
        channel_id: ChannelId,
        /// New setting.
        share: SharePolicy,
    },
    /// Enables or disables the chat formatting of a channel (F199).
    SetChannelFormatting {
        /// Targeted channel.
        channel_id: ChannelId,
        /// New setting.
        formatting: ChannelFormatting,
    },

    // --- Voice ---
    /// Joins a voice channel; leaves the previous one on this server (F07).
    JoinVoice {
        /// Voice channel to join.
        channel_id: ChannelId,
        /// Chosen microphone and headset, known from arrival (F140).
        self_voice: SelfVoice,
    },
    /// Leaves the current voice channel.
    LeaveVoice,
    /// Changes one's microphone/headset state while in voice (F140).
    SetSelfVoice {
        /// New state.
        state: SelfVoice,
    },
    /// SDP offer from the client (opening or renegotiation of a WebRTC session).
    SdpOffer {
        /// Targeted session, and the roles of its tracks for `screen`: in
        /// JSON, the fields `session` and `tracks`.
        #[serde(flatten)]
        session: OfferSession,
        /// Session description.
        sdp: SessionDescription,
    },
    /// SDP answer from the client to an offer of the server (renegotiation).
    SdpAnswer {
        /// Targeted session.
        session: MediaSession,
        /// Session description.
        sdp: SessionDescription,
    },
    /// Local ICE candidate of the client.
    IceCandidate {
        /// Targeted session.
        session: MediaSession,
        /// Candidate line.
        candidate: IceCandidateLine,
    },
    /// The client starts or stops speaking (F25).
    SetSpeaking {
        /// New state.
        state: SpeakingState,
    },

    // --- Voice moderation (admins, F108 to F111) ---
    /// Mutes or unmutes the microphone of a user, connected or not.
    ServerMute {
        /// Targeted user.
        user_id: UserId,
        /// Muted or restored.
        state: ServerMute,
    },
    /// Moves a user in voice to another voice channel.
    MoveVoice {
        /// Targeted user.
        user_id: UserId,
        /// Destination voice channel.
        channel_id: ChannelId,
    },
    /// Removes a user from voice; they stay connected.
    RemoveFromVoice {
        /// Targeted user.
        user_id: UserId,
    },

    // --- Screen sharing (F117 to F124) ---
    /// Announces a share in one's voice channel.
    StartShare {
        /// Whole screen or window.
        source: ShareSource,
        /// With or without sound.
        audio: ShareAudio,
    },
    /// Stops one's share, or another's for an admin.
    StopShare {
        /// Sharer.
        user_id: UserId,
    },

    // --- Chat ---
    /// Sends a message in a channel (F30, F234).
    SendMessage {
        /// Targeted channel.
        channel_id: ChannelId,
        /// Text as written and uploads that become its files: in JSON,
        /// the fields `body` and `attachments`.
        #[serde(flatten)]
        content: OutgoingContent,
        /// Message it replies to (F211); `null` or absent: none.
        #[serde(default)]
        reply_to: Option<MessageId>,
    },
    /// Edits one of one's messages (F33, F238).
    EditMessage {
        /// Targeted message.
        message_id: MessageId,
        /// New text; `null`: the message keeps only its files. The field
        /// is required: an absent `body` is refused, not read as `null`.
        #[serde(deserialize_with = "Option::deserialize")]
        body: Option<MessageBody>,
        /// Files removed from the message; absent: none.
        #[serde(default)]
        remove_attachments: FileIds,
    },
    /// Deletes a message: one's own, or any for an admin (F33, F34).
    DeleteMessage {
        /// Targeted message.
        message_id: MessageId,
    },
    /// Requests a page of at most 50 messages, placed by its anchor
    /// (F32, F214); answer `history`.
    FetchHistory {
        /// Targeted channel.
        channel_id: ChannelId,
        /// Where the page starts.
        anchor: HistoryAnchor,
    },
    /// Marks a channel as read up to this message included (F35).
    MarkRead {
        /// Targeted channel.
        channel_id: ChannelId,
        /// Last read message.
        message_id: MessageId,
    },
    /// Adds one's reaction to a message (F206).
    AddReaction {
        /// Targeted message.
        message_id: MessageId,
        /// Emoji.
        emoji: Emoji,
    },
    /// Removes one's reaction from a message (F206).
    RemoveReaction {
        /// Targeted message.
        message_id: MessageId,
        /// Emoji.
        emoji: Emoji,
    },
    /// Removes this emoji from the message, for everyone (admins, F210).
    ClearReaction {
        /// Targeted message.
        message_id: MessageId,
        /// Emoji.
        emoji: Emoji,
    },
    /// Asks who reacted with this emoji (F208); answer `reactors`.
    FetchReactors {
        /// Targeted message.
        message_id: MessageId,
        /// Emoji.
        emoji: Emoji,
    },
    /// Pins a message (admins, F217).
    PinMessage {
        /// Targeted message.
        message_id: MessageId,
    },
    /// Unpins a message (admins, F217).
    UnpinMessage {
        /// Targeted message.
        message_id: MessageId,
    },
    /// Requests a page of pinned messages (F218); answer `pins`.
    FetchPins {
        /// Targeted channel.
        channel_id: ChannelId,
        /// Pinned messages older than this message; `null`: the most recent.
        before: Option<MessageId>,
    },
    /// Searches in messages (F220, F221); answer `search_results`.
    SearchMessages {
        /// A channel or the whole server.
        scope: SearchScope,
        /// Searched text.
        query: SearchQuery,
        /// Results older than this message; `null`: the most recent.
        before: Option<MessageId>,
    },

    // --- Moderation and administration (admins) ---
    /// Kicks a connected user.
    Kick {
        /// Targeted user.
        user_id: UserId,
    },
    /// Bans an identity, permanently or for a duration (F41).
    Ban {
        /// Targeted user.
        user_id: UserId,
        /// Duration of the ban.
        duration: BanDuration,
    },
    /// Lifts the ban of an identity (F90).
    Unban {
        /// Banned identity.
        public_key: PublicKey,
    },
    /// Promotes or demotes a user.
    SetRole {
        /// Targeted user.
        user_id: UserId,
        /// New role.
        role: Role,
    },
    /// Renames the server.
    SetServerName {
        /// New name.
        name: ServerName,
    },
    /// Changes the server password; `null` makes the server public.
    SetServerPassword {
        /// New password.
        password: Option<ServerPassword>,
    },

    // --- Configuration (admins, F87 to F89) ---
    /// Configuration requests, in their own module; in JSON, tagged by
    /// `type` like the others.
    #[serde(untagged)]
    Config(ConfigRequest),

    // --- Protocol 6: files, GIF library, storage (F233 to F260) ---
    /// Requests of protocol 6, in their own module; in JSON, tagged by
    /// `type` like the others.
    #[serde(untagged)]
    Files(FileRequest),

    // --- Protocol 8: nickname, status, profile (F277 to F309) ---
    /// Requests of protocol 8, in their own module; in JSON, tagged by
    /// `type` like the others.
    #[serde(untagged)]
    Profile(ProfileRequest),

    // --- Protocol 9: direct messages, blocking, server picture ---
    /// Requests of protocol 9 (F315 to F366), in their own module; in
    /// JSON, tagged by `type` like the others.
    #[serde(untagged)]
    Direct(DirectRequest),

    // --- Protocol 10: link previews ---
    /// Requests of protocol 10 (F394 to F399); in JSON, tagged by `type`.
    #[serde(untagged)]
    LinkPreview(LinkPreviewRequest),
    /// Requests of protocol 11 (F429, F438); in JSON, tagged by `type`.
    #[serde(untagged)]
    Priority(PriorityRequest),
    /// Requests of protocol 12 (F456 to F487); in JSON, tagged by `type`.
    #[serde(untagged)]
    Video(VideoRequest),
}

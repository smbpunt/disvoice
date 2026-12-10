//! Disvoice protocol: WebSocket messages (JSON tagged by a `type` field),
//! shared types validated at construction and common constants.
//!
//! This crate does no I/O: it only describes what flows between the client
//! and the server. The full description of the protocol is in
//! `docs/PROTOCOL.md`.

#![warn(missing_docs)]

mod auth;
mod constants;
mod error;
mod messages;
mod types;

pub use auth::{AUTH_DOMAIN, auth_payload};
pub use constants::*;
pub use error::{ErrorCode, ValidationError};
pub use messages::client::{ClientFrame, ClientMessage};
pub use messages::server::ServerMessage;
pub use types::binary::{AdminToken, Challenge, ConfigRevision, PublicKey, Signature};
pub use types::chat::{
    HistoryAnchor, MessageReaction, OwnReaction, PinState, ReactionChange, ReactionCount, Reactor,
    Reply, SearchScope,
};
pub use types::config::{
    ChangeAction, ChangeSummary, ChangeSummaryRule, ConfigChange, ConfigText, DeletionPolicy,
};
pub use types::emoji::Emoji;
pub use types::ids::{
    CategoryId, CategoryMarker, ChannelId, ChannelMarker, Id, MessageId, MessageMarker, UserId,
    UserMarker,
};
pub use types::mention::{MentionSet, MentionedUsers};
pub use types::model::{
    CategoryInfo, ChannelAudience, ChannelFormatting, ChannelInfo, ChannelKind, ChannelType,
    ChatMessage, DisconnectReason, HistoryMode, HistoryState, OnlineUser, Role, ServerAccess,
    ServerSnapshot, SpeakingState, UnreadCount, VoiceState,
};
pub use types::share::{
    ShareAudio, ShareInfo, SharePolicy, ShareSource, ShareStopReason, VideoBitrate,
};
pub use types::text::{
    BoundedText, CategoryName, ChannelName, Edges, IceCandidateLine, IceCandidateRule, Lines,
    MediaId, MediaIdRule, MessageBody, MessageBodyRule, NameRule, Nickname, NicknameKey,
    NicknameRule, PasswordRule, SdpRule, SearchQuery, SearchQueryRule, ServerName, ServerPassword,
    SessionDescription, TextRule,
};
pub use types::values::{
    BanDuration, BanExpiry, BanSeconds, Bitrate, Position, RequestId, Timestamp,
};
pub use types::voice::{MediaSession, SelfVoice, ServerMute, VoiceJoinReason, VoiceLeaveReason};

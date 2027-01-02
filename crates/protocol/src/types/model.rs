//! Shared state structures: channels, users, messages.

use serde::{Deserialize, Serialize};

use crate::known::{Named, known_elements, known_or_none};
use crate::types::avatar::AvatarId;
use crate::types::binary::ThemeId;
use crate::types::chat::{PinState, Reply};
use crate::types::content::MessageContent;
use crate::types::direct_members::{DirectPeers, ServerFeatures};
use crate::types::files::FileLimits;
use crate::types::gifs::GifLibraryState;
use crate::types::ids::{CategoryId, ChannelId, MessageId, RoleId, UserId};
use crate::types::link_preview::LinkPreview;
use crate::types::mention::MentionSet;
use crate::types::playback::ChannelPlayback;
use crate::types::priority::PriorityAttenuation;
use crate::types::profile::{MemberCount, ProfileFeatures, Status};
use crate::types::roles::{RolesView, Standing};
use crate::types::settings::{ChannelActions, OwnSettings};
use crate::types::share::ShareInfo;
use crate::types::storage::{Retention, StorageAlert};
use crate::types::text::{CategoryName, ChannelName, Nickname, ServerName};
use crate::types::values::{BanExpiry, Bitrate, Position, Timestamp};
use crate::types::video::{VideoLimits, WebcamInfo, received_limits};
use crate::types::voice::{SelfVoice, ServerMute, SpeechRight};

/// Access to the server. In JSON: `"public"` or `"password_protected"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerAccess {
    /// No password asked.
    Public,
    /// A server password is asked at connection.
    PasswordProtected,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// Channel type requested at creation (F11). In JSON: `"voice"` or `"text"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelType {
    /// Voice channel, with its own chat.
    Voice,
    /// Text-only channel.
    Text,
}

/// Kind of an existing channel. In JSON: `{"type":"text"}` or
/// `{"type":"voice","bitrate":64}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChannelKind {
    /// Voice channel.
    Voice {
        /// Audio bitrate that applies there (F26).
        bitrate: Bitrate,
    },
    /// Text-only channel.
    Text,
}

impl ChannelKind {
    /// Type of the channel, without its settings.
    pub fn channel_type(self) -> ChannelType {
        match self {
            ChannelKind::Voice { .. } => ChannelType::Voice,
            ChannelKind::Text => ChannelType::Text,
        }
    }
}

/// History of a channel (F53). In JSON: `"full"` or `"since_join"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryMode {
    /// The whole history is readable by everyone.
    Full,
    /// A user only reads the messages posted after their arrival
    /// (F54); default value.
    #[default]
    SinceJoin,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// Formatting of a channel's chat (F199). In JSON: `"enabled"` or
/// `"disabled"`. The setting touches no message: the client displays the
/// plain or formatted text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelFormatting {
    /// Formatted text; default value.
    #[default]
    Enabled,
    /// Plain text, markup characters included (F200).
    Disabled,
}

/// Category of channels (F10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategoryInfo {
    /// Identifiant.
    pub id: CategoryId,
    /// Displayed name.
    pub name: CategoryName,
    /// Position among the categories.
    pub position: Position,
    /// How many settings have a value of its own; absent for whoever is not an
    /// admin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_settings: Option<OwnSettings>,
}

/// Channel, placed in a category or outside any category (F10, F11), with its
/// settings as they apply, wherever they are set (F611), and what the session
/// may do there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelInfo {
    /// Identifiant.
    pub id: ChannelId,
    /// Parent category; `null` for a channel outside any category.
    pub category_id: Option<CategoryId>,
    /// Displayed name.
    pub name: ChannelName,
    /// Voice or text.
    pub kind: ChannelKind,
    /// Position among the channels of the same category.
    pub position: Position,
    /// Full history or since arrival (F53).
    pub history: HistoryMode,
    /// Chat formatting, for a text channel as well as a voice one (F199).
    pub formatting: ChannelFormatting,
    /// How long the files of its messages are kept (F258).
    pub keep_files: Retention,
    /// How long its messages are kept (F258).
    pub keep_messages: Retention,
    /// What the session may do there (F604). Without `view`, it is only invited
    /// to its voice (F110).
    pub can: ChannelActions,
    /// How many settings have a value of its own; absent for whoever is not an
    /// admin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_settings: Option<OwnSettings>,
}

impl Named for ChannelInfo {
    type Word = ChannelType;
    const AT: &'static str = "/kind/type";
}

/// User currently connected to the server and visible to the session
/// (F286).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnlineUser {
    /// Identifiant.
    pub user_id: UserId,
    /// Nickname.
    pub nickname: Nickname,
    /// Their roles, and what protects them.
    #[serde(flatten)]
    pub standing: Standing,
    /// Status shown to the session; `invisible` only about itself (F285).
    pub status: Status,
    /// Profile picture; `null`: none (F300).
    #[serde(deserialize_with = "Option::deserialize")]
    pub avatar: Option<AvatarId>,
}

/// Presence of a user in a voice channel (F12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceState {
    /// User present.
    pub user_id: UserId,
    /// Voice channel joined.
    pub channel_id: ChannelId,
    /// Microphone muted or not by an admin (F108, F109).
    pub server_mute: ServerMute,
    /// Microphone and headset chosen by the user (F140).
    pub self_voice: SelfVoice,
    /// May they speak there, or do they only listen (F605)?
    pub speech: SpeechRight,
}

/// Number of unread messages of a channel for the connected user (F35).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnreadCount {
    /// Channel concerned.
    pub channel_id: ChannelId,
    /// Number of messages after the last read message.
    pub count: u64,
    /// Among them, those that mention the user by `@nickname`
    /// (F115, F152).
    pub mentions: u64,
    /// Among them, those that carry `@tous` (F116, F152). A message never
    /// counts in both.
    pub everyone_mentions: u64,
    /// Among them, those that reply to a message of the user without
    /// mentioning them (F215). A message counts in only one of `mentions`,
    /// `everyone_mentions` and `replies`, in that order of priority.
    pub replies: u64,
}

/// State of the server sent once authentication has succeeded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerSnapshot {
    /// Name of the server.
    pub name: ServerName,
    /// Public or password-protected.
    pub access: ServerAccess,
    /// Categories, in position order.
    pub categories: Vec<CategoryInfo>,
    /// Channels, sorted by category then position.
    #[serde(deserialize_with = "known_elements")]
    pub channels: Vec<ChannelInfo>,
    /// Roles of the server, and the rights of the session (F592 to F598).
    pub roles: RolesView,
    /// Connected users visible to the session, oneself included (F286).
    pub users: Vec<OnlineUser>,
    /// Presences in voice channels.
    pub voice_states: Vec<VoiceState>,
    /// Unread per channel, and per conversation of the session not
    /// hidden, at most the `MAX_UNREAD_CONVERSATIONS` most recently active
    /// ones (F324); an absent place has no unread.
    pub unread: Vec<UnreadCount>,
    /// Ongoing screen shares (F120).
    pub shares: Vec<ShareInfo>,
    /// Webcams that are on (F478).
    pub webcams: Vec<WebcamInfo>,
    /// What the visible voice channels play (F543); a channel where nothing
    /// plays is absent.
    #[serde(deserialize_with = "known_elements")]
    pub playbacks: Vec<ChannelPlayback>,
    /// Limits of the shares and webcams (F125, F470, F472, F473).
    #[serde(deserialize_with = "received_limits")]
    pub video_limits: VideoLimits,
    /// How much a priority speaker lowers the others (F437). Who speaks
    /// with priority is not here (F440).
    pub priority_attenuation_percent: PriorityAttenuation,
    /// Limits of the files (F234).
    pub file_limits: FileLimits,
    /// GIF library enabled or not (F252).
    pub gif_library: GifLibraryState,
    /// Storage alert (F260); always `none` for a member.
    pub storage_alert: StorageAlert,
    /// Identities that connected at least once, banned included (F314);
    /// `null` for whoever does not see the members (F602).
    #[serde(deserialize_with = "Option::deserialize")]
    pub member_count: Option<MemberCount>,
    /// Parts of the profile enabled by the server (F312).
    pub profile_features: ProfileFeatures,
    /// Picture of the server (F363); `null`: none, or disabled.
    #[serde(deserialize_with = "Option::deserialize")]
    pub photo: Option<AvatarId>,
    /// Theme of the server (F506); `null`: none. Its values are asked for by
    /// `fetch_server_theme`.
    #[serde(deserialize_with = "Option::deserialize")]
    pub theme: Option<ThemeId>,
    /// Parts of the server enabled or not: direct messages, groups, picture
    /// of the server, link previews, music and videos (F340, F366, F399,
    /// F542, F546).
    pub features: ServerFeatures,
    /// Members with whom the session has the most direct messages (F373);
    /// empty when direct messages are disabled.
    pub direct_peers: DirectPeers,
}

/// Chat message (F30, F31, F33).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    /// Identifier, increasing over time.
    pub id: MessageId,
    /// Channel of the message.
    pub channel_id: ChannelId,
    /// Author.
    pub author_id: UserId,
    /// Nickname of the author at display time.
    pub author_nickname: Nickname,
    /// Profile picture of the author; `null`: none (F300).
    #[serde(deserialize_with = "Option::deserialize")]
    pub author_avatar: Option<AvatarId>,
    /// Highest role of the author, connected or not; its name and its color
    /// are in `RolesView`.
    pub author_role: RoleId,
    /// Plain text, files and mention spans, or note of a playback: in JSON,
    /// the field `kind`, then `body` (text or `null`), `attachments` and
    /// `mention_spans` (F30, F234, F281), or `media`, `video_id`, `title`
    /// and `outcome` (F539).
    #[serde(flatten)]
    pub content: MessageContent,
    /// Date and time of sending.
    pub created_at: Timestamp,
    /// Date of the last edit; `null` if never edited (F33).
    pub edited_at: Option<Timestamp>,
    /// Mentions resolved by the server (F112, F114).
    pub mentions: MentionSet,
    /// Quoted message, as seen by the recipient; `null`: not a reply
    /// (F211).
    pub reply: Option<Reply>,
    /// Pinned or not (F219).
    pub pin: PinState,
    /// Preview of its first link (F381); `null`: none, or not yet. The
    /// field is required. Never in a quote (F383).
    #[serde(deserialize_with = "known_or_none")]
    pub link_preview: Option<LinkPreview>,
}

/// Are there messages left on this side of a page (F32, F214)? In JSON:
/// `"more"` or `"complete"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryState {
    /// More messages exist on this side.
    More,
    /// The end of the channel is reached on this side.
    Complete,
}

/// Is the user speaking (F25)? In JSON: `"speaking"` or `"silent"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeakingState {
    /// The client's voice detection is active.
    Speaking,
    /// Silence.
    Silent,
}

/// Reason for a disconnection decided by the server.
///
/// In JSON: `{"kind":"kicked"}`, `{"kind":"banned","expiry":{…}}`,
/// `{"kind":"session_replaced"}` or `{"kind":"server_shutdown"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DisconnectReason {
    /// Kicked by an admin.
    Kicked,
    /// Banned by an admin (F41).
    Banned {
        /// End of the ban.
        expiry: BanExpiry,
    },
    /// The same identity connected from another session.
    SessionReplaced,
    /// The server is shutting down.
    ServerShutdown,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

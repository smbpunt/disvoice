//! Administration menu (F13, F26, F40, F41, F438), as the interface draws
//! it.

use disvoice_protocol::{CategoryId, ChannelId, Role, UserId};

use super::{ChannelKindView, FieldView};
use crate::app::intent::{AdminTab, BanChoice};

/// Possible category of a new channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentOption {
    /// Category; `None`: outside a category.
    pub id: Option<CategoryId>,
    /// Name.
    pub name: String,
    /// Current choice.
    pub selected: bool,
}

/// Category in the administration menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminCategoryView {
    /// Category.
    pub id: CategoryId,
    /// Name.
    pub name: String,
    /// Being renamed: the field is displayed in its place.
    pub renaming: bool,
    /// Can move up.
    pub can_up: bool,
    /// Can move down.
    pub can_down: bool,
}

/// Channel in the administration menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminChannelView {
    /// Channel.
    pub id: ChannelId,
    /// Name.
    pub name: String,
    /// Text or voice.
    pub kind: ChannelKindView,
    /// Its category, or "No category".
    pub category: super::SelectView,
    /// Bitrate of a voice channel (F26).
    pub bitrate: Option<super::SelectView>,
    /// History: full or since arrival (F57).
    pub history: super::SelectView,
    /// Access: everyone or reserved to admins (F73).
    pub audience: super::SelectView,
    /// Chat formatting: enabled or disabled (F199).
    pub formatting: super::SelectView,
    /// Who may send files: everyone, admins, nobody (F236).
    pub files: super::SelectView,
    /// Right to share the screen of a voice channel (F119).
    pub share: Option<super::SelectView>,
    /// Right to turn on one's webcam in a voice channel (F469).
    pub webcam: Option<super::SelectView>,
    /// Right to launch music and videos in a voice channel (F541).
    pub playback: Option<super::SelectView>,
    /// Files and messages kept (F258): opens their choice.
    pub retention: super::RetentionOptionView,
    /// Being renamed.
    pub renaming: bool,
    /// Can move up in its category.
    pub can_up: bool,
    /// Can move down in its category.
    pub can_down: bool,
}

/// Online user in the administration menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminMemberView {
    /// User.
    pub id: UserId,
    /// Nickname.
    pub nickname: String,
    /// Role in full words, "(you)" for oneself.
    pub role: String,
    /// Promotion or demotion offered.
    pub role_change: RoleChange,
    /// The user themselves: neither kick nor ban.
    pub me: bool,
}

/// Role change offered for a member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleChange {
    /// Button label.
    pub label: String,
    /// Role given.
    pub role: Role,
}

/// Ban duration offered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BanOption {
    /// Choice.
    pub choice: BanChoice,
    /// Label.
    pub label: String,
    /// Current choice.
    pub selected: bool,
}

/// Ban being prepared (F41).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BanView {
    /// Targeted nickname.
    pub nickname: String,
    /// Durations offered.
    pub choices: Vec<BanOption>,
    /// Duration typed, displayed for the "other duration" choice.
    pub custom: Option<FieldView>,
    /// Invalid duration.
    pub error: Option<String>,
}

/// Administration menu (F13, F26, F40, F41).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminView {
    /// Name of the administered server.
    pub title: String,
    /// Displayed tab.
    pub tab: AdminTab,
    /// Server refusal or input error.
    pub error: Option<String>,
    /// Confirmation requested before a destructive action.
    pub confirm: Option<String>,
    /// Name of a new category.
    pub new_category: FieldView,
    /// Name of a new channel.
    pub new_channel: FieldView,
    /// Type of the new channel.
    pub new_kind: ChannelKindView,
    /// Possible categories of the new channel.
    pub parents: Vec<ParentOption>,
    /// Categories, in order.
    pub categories: Vec<AdminCategoryView>,
    /// Channels, in order.
    pub channels: Vec<AdminChannelView>,
    /// New name being typed.
    pub rename: Option<FieldView>,
    /// Online users.
    pub members: Vec<AdminMemberView>,
    /// Ban being prepared.
    pub ban: Option<BanView>,
    /// Server name.
    pub server_name: FieldView,
    /// New password.
    pub server_password: FieldView,
    /// Current access in full words.
    pub access: String,
    /// Attenuation of the priority speaker (F438).
    pub attenuation: super::SelectView,
    /// Music and videos on or off for the whole server (F542).
    pub playback: super::SelectView,
    /// State of the music program, on the "Server" tab (F546).
    pub music_program: Option<super::MusicProgramView>,
    /// Limits of the videos, on the "Server" tab (F470, F472, F473).
    pub video_limits: Option<super::VideoLimitsView>,
    /// "GIF" tab, when it is shown (F251, F252).
    pub gifs: Option<super::gif_types::AdminGifsView>,
    /// "Storage" tab, when displayed (F255).
    pub storage: Option<super::StorageView>,
    /// Deletion shown before its confirmation (F256, F258).
    pub removal: Option<super::RemovalView>,
    /// Retention choice open for a channel (F258).
    pub retention: Option<super::RetentionEditView>,
    /// "Link previews" tab, when displayed (F398 to F400).
    pub link_previews: Option<super::AdminPreviewsView>,
    /// "Theme" tab, when displayed (F506).
    pub theme: Option<super::AdminThemeView>,
}

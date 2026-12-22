//! Administration menu (F13, F26, F40, F41, F438), as the interface draws
//! it.

use disvoice_protocol::{CategoryId, ChannelId, Role, UserId};

use super::{ChannelKindView, FieldView};
use crate::app::intent::{AdminIntent, AdminTab, BanChoice};

/// Possible category of a new channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentOption {
    /// Category; `None`: outside a category.
    pub id: Option<CategoryId>,
    /// Nom.
    pub name: String,
    /// Choix actuel.
    pub selected: bool,
}

/// Category in the administration menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminCategoryView {
    /// Category.
    pub id: CategoryId,
    /// Nom.
    pub name: String,
    /// Being renamed: the field is displayed in its place.
    pub renaming: bool,
    /// Peut monter.
    pub can_up: bool,
    /// Peut descendre.
    pub can_down: bool,
}

/// Channel in the administration menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminChannelView {
    /// Canal.
    pub id: ChannelId,
    /// Nom.
    pub name: String,
    /// Text or voice.
    pub kind: ChannelKindView,
    /// Name of its category, or "No category".
    pub category: String,
    /// Bitrate of a voice channel (F26).
    pub bitrate: Option<String>,
    /// The bitrate can go down.
    pub can_slower: bool,
    /// The bitrate can go up.
    pub can_faster: bool,
    /// History: full or since arrival (F57).
    pub history: ChannelSettingView,
    /// Access: everyone or reserved to admins (F73).
    pub audience: ChannelSettingView,
    /// Chat formatting: enabled or disabled (F199).
    pub formatting: ChannelSettingView,
    /// Who may send files: everyone, admins, nobody (F236).
    pub files: ChannelSettingView,
    /// Right to share the screen of a voice channel (F119).
    pub share: Option<ChannelSettingView>,
    /// Files and messages kept (F258): opens their choice.
    pub retention: super::RetentionOptionView,
    /// En cours de renommage.
    pub renaming: bool,
    /// Can move up in its category.
    pub can_up: bool,
    /// Can move down in its category.
    pub can_down: bool,
}

/// Setting of a channel, changed with a click to the other value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelSettingView {
    /// Valeur actuelle en toutes lettres.
    pub label: String,
    /// The value differs from the default one (full history, reserved
    /// channel, restricted share, formatting disabled): to
    /// highlight.
    pub highlighted: bool,
    /// Click action: switch to the other value (to the next one for the
    /// right to share).
    pub action: AdminIntent,
}

/// Online user in the administration menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminMemberView {
    /// Utilisateur.
    pub id: UserId,
    /// Pseudo.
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
    /// Choix.
    pub choice: BanChoice,
    /// Label.
    pub label: String,
    /// Choix actuel.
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
    /// Nouveau nom en cours de saisie.
    pub rename: Option<FieldView>,
    /// Utilisateurs en ligne.
    pub members: Vec<AdminMemberView>,
    /// Ban being prepared.
    pub ban: Option<BanView>,
    /// Server name.
    pub server_name: FieldView,
    /// Nouveau mot de passe.
    pub server_password: FieldView,
    /// Current access in full words.
    pub access: String,
    /// Attenuation of the priority speaker (F438).
    pub attenuation: super::AttenuationView,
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
}

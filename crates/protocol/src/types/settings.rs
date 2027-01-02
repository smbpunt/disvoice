//! Settings of the channels (F604, F611): ten lists of roles, « Who can? »,
//! and five other settings, each set for the whole server, for a category or
//! for a channel. The most precise one applies; a category or a channel
//! without a value of its own follows what is above it.

use serde::{Deserialize, Serialize};

use crate::error::ValidationError;
use crate::known::{Named, known_list};
use crate::types::bounded::{BoundedInt, RangeRule};
use crate::types::ids::{CategoryId, ChannelId};
use crate::types::lists::{BoundedList, ListRule, unique_by};
use crate::types::model::{ChannelFormatting, ChannelType, HistoryMode};
use crate::types::roles::RoleIds;
use crate::types::storage::Retention;
use crate::types::values::Bitrate;

/// What someone does in a channel, allowed by a list of roles (F604). In
/// JSON: its name, as `"send_files"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelAction {
    /// See the channel, read it, and join its voice.
    View,
    /// Write messages there.
    Write,
    /// React to its messages.
    React,
    /// Send files and GIFs there.
    SendFiles,
    /// Mention all its readers.
    MentionEveryone,
    /// Speak in its voice.
    Speak,
    /// Share one's screen there.
    Share,
    /// Turn one's webcam on there.
    Webcam,
    /// Launch music or a video there.
    Launch,
    /// Control the music and the videos of the others, and their order.
    Control,
}

impl ChannelAction {
    /// The ten actions, in the order of the settings.
    pub const ALL: [Self; 10] = [
        Self::View,
        Self::Write,
        Self::React,
        Self::SendFiles,
        Self::MentionEveryone,
        Self::Speak,
        Self::Share,
        Self::Webcam,
        Self::Launch,
        Self::Control,
    ];

    /// Does it exist in a channel of this type? The last five are for the
    /// voice channels.
    pub fn exists_in(self, channel: ChannelType) -> bool {
        match (self, channel) {
            (_, ChannelType::Voice) => true,
            (
                Self::View | Self::Write | Self::React | Self::SendFiles | Self::MentionEveryone,
                ChannelType::Text,
            ) => true,
            (
                Self::Speak | Self::Share | Self::Webcam | Self::Launch | Self::Control,
                ChannelType::Text,
            ) => false,
        }
    }
}

/// Set of actions allowed in a channel. In JSON: a number, the sum of 2^n for
/// each action, n being its rank in [`ChannelAction::ALL`]; the state of a
/// server has one per channel, so it is kept short. The actions that this
/// version does not know are left out: they are never allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(from = "u64", into = "u16")]
pub struct ChannelActions(u16);

impl ChannelActions {
    /// Every action.
    pub const ALL: Self = Self((1 << ChannelAction::ALL.len()) - 1);

    /// Is this action allowed?
    pub fn contains(self, action: ChannelAction) -> bool {
        self.0 & Self::bit(action) != 0
    }

    /// Actions allowed, in the order of the settings.
    pub fn iter(self) -> impl Iterator<Item = ChannelAction> {
        ChannelAction::ALL
            .into_iter()
            .filter(move |action| self.contains(*action))
    }

    const fn bit(action: ChannelAction) -> u16 {
        1 << action as u16
    }
}

impl FromIterator<ChannelAction> for ChannelActions {
    fn from_iter<I: IntoIterator<Item = ChannelAction>>(actions: I) -> Self {
        let bits = actions.into_iter().map(Self::bit);
        Self(bits.fold(0, |all, bit| all | bit))
    }
}

impl From<u64> for ChannelActions {
    fn from(bits: u64) -> Self {
        // The mask fits in the type: what it keeps does too.
        Self((bits & u64::from(Self::ALL.0)) as u16)
    }
}

impl From<ChannelActions> for u16 {
    fn from(actions: ChannelActions) -> Self {
        actions.0
    }
}

/// Rule for a number of own values. It is only shown: a newer version, with
/// more settings than the fifteen of this one, can count more.
#[derive(Debug)]
pub enum OwnSettingsRule {}
impl RangeRule for OwnSettingsRule {
    const FIELD: &'static str = "own_settings";
    const MIN: u64 = 0;
    const MAX: u64 = u32::MAX as u64;
}

/// How many settings a channel or a category has a value of its own for.
pub type OwnSettings = BoundedInt<OwnSettingsRule>;

/// What a setting is set for. In JSON: `{"kind":"server"}`,
/// `{"kind":"category","category_id":2}` or
/// `{"kind":"channel","channel_id":5}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SettingsScope {
    /// Every channel: the values that the others follow.
    Server,
    /// The channels of this category.
    Category {
        /// Category.
        category_id: CategoryId,
    },
    /// This channel alone.
    Channel {
        /// Channel.
        channel_id: ChannelId,
    },
}

/// One of the fifteen settings. In JSON: `{"setting":"allowed",
/// "action":"view"}` for a list of roles, `{"setting":"history"}`,
/// `"formatting"`, `"keep_files"`, `"keep_messages"` or `"bitrate"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "setting", rename_all = "snake_case")]
pub enum SettingKey {
    /// Roles that may do this.
    Allowed {
        /// Action.
        action: ChannelAction,
    },
    /// Whole history, or since the arrival (F53).
    History,
    /// Formatting of the chat (F199).
    Formatting,
    /// How long the files are kept (F258).
    KeepFiles,
    /// How long the messages are kept (F258).
    KeepMessages,
    /// Audio bitrate of a voice channel (F26).
    Bitrate,
}

impl SettingKey {
    /// Every setting: the ten lists, then the five others.
    pub fn all() -> impl Iterator<Item = Self> {
        let lists = ChannelAction::ALL.map(|action| Self::Allowed { action });
        let others = [
            Self::History,
            Self::Formatting,
            Self::KeepFiles,
            Self::KeepMessages,
            Self::Bitrate,
        ];
        lists.into_iter().chain(others)
    }

    /// Does it exist for a channel of this type?
    pub fn exists_in(self, channel: ChannelType) -> bool {
        match self {
            Self::Allowed { action } => action.exists_in(channel),
            Self::History | Self::Formatting | Self::KeepFiles | Self::KeepMessages => true,
            Self::Bitrate => match channel {
                ChannelType::Voice => true,
                ChannelType::Text => false,
            },
        }
    }
}

/// A setting and its value. In JSON: `{"setting":"allowed","action":"view",
/// "roles":[4]}`, `{"setting":"history","history":"full"}`…
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "setting", rename_all = "snake_case")]
pub enum SettingValue {
    /// Roles that may do this, their descendants included. An empty list:
    /// the admins alone.
    Allowed {
        /// Action.
        action: ChannelAction,
        /// Roles, neither the admins' nor the visitors'.
        roles: RoleIds,
    },
    /// Whole history, or since the arrival (F53).
    History {
        /// Value.
        history: HistoryMode,
    },
    /// Formatting of the chat (F199).
    Formatting {
        /// Value.
        formatting: ChannelFormatting,
    },
    /// How long the files are kept (F258).
    KeepFiles {
        /// Value.
        keep_files: Retention,
    },
    /// How long the messages are kept (F258).
    KeepMessages {
        /// Value.
        keep_messages: Retention,
    },
    /// Audio bitrate of a voice channel (F26).
    Bitrate {
        /// Value.
        bitrate: Bitrate,
    },
}

impl SettingValue {
    /// The setting, without its value.
    pub fn key(&self) -> SettingKey {
        match self {
            Self::Allowed { action, .. } => SettingKey::Allowed { action: *action },
            Self::History { .. } => SettingKey::History,
            Self::Formatting { .. } => SettingKey::Formatting,
            Self::KeepFiles { .. } => SettingKey::KeepFiles,
            Self::KeepMessages { .. } => SettingKey::KeepMessages,
            Self::Bitrate { .. } => SettingKey::Bitrate,
        }
    }
}

/// A value set above, and where.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Followed<T> {
    /// Value.
    pub value: T,
    /// Where it is set: the server or the category.
    pub from: SettingsScope,
}

/// Value of a setting for a scope, and where it comes from (F611).
///
/// In JSON: `{"kind":"own","value":…,"above":{"value":…,"from":…}}` or
/// `{"kind":"followed","value":…,"from":…}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SettingState<T> {
    /// Set there.
    Own {
        /// Value.
        value: T,
        /// What it would follow without it; `null` for the server, above
        /// which there is nothing.
        above: Option<Followed<T>>,
    },
    /// Set above.
    Followed(Followed<T>),
}

impl<T> SettingState<T> {
    /// The value that applies.
    pub fn value(&self) -> &T {
        match self {
            Self::Own { value, .. } => value,
            Self::Followed(followed) => &followed.value,
        }
    }
}

/// Channels under a scope that do not follow it for a setting. In JSON:
/// `{"kind":"none"}`, `{"kind":"one","channel_id":5}` or
/// `{"kind":"several","count":3}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SettingExceptions {
    /// They all follow it.
    None,
    /// All of them but this one.
    One {
        /// Channel.
        channel_id: ChannelId,
    },
    /// Several do not.
    Several {
        /// How many.
        count: u32,
    },
}

/// A setting of a scope, as the admins see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setting<T> {
    /// Its value, and where it comes from.
    pub state: SettingState<T>,
    /// The channels under it that do not follow it; none for a channel.
    pub exceptions: SettingExceptions,
}

/// List of roles of an action, for a scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionSetting {
    /// Action.
    pub action: ChannelAction,
    /// Roles that may do it.
    pub roles: Setting<RoleIds>,
}

impl Named for ActionSetting {
    type Word = ChannelAction;
    const AT: &'static str = "/action";
}

/// Rule for the lists of a scope: each action once.
#[derive(Debug)]
pub enum ActionSettingsRule {}
impl ListRule for ActionSettingsRule {
    type Item = ActionSetting;
    const FIELD: &'static str = "allowed";
    const MIN: usize = 0;
    const MAX: usize = ChannelAction::ALL.len();
    fn check(items: &[ActionSetting]) -> Result<(), ValidationError> {
        unique_by(items, |setting| setting.action, Self::FIELD)
    }
}

/// Lists of a scope, one per action that exists there.
pub type ActionSettings = BoundedList<ActionSettingsRule>;

/// Every setting of a scope, for the admins alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeSettings {
    /// « Who can? »: ten lists, five for a text channel.
    #[serde(deserialize_with = "known_list")]
    pub allowed: ActionSettings,
    /// Whole history, or since the arrival.
    pub history: Setting<HistoryMode>,
    /// Formatting of the chat.
    pub formatting: Setting<ChannelFormatting>,
    /// How long the files are kept.
    pub keep_files: Setting<Retention>,
    /// How long the messages are kept.
    pub keep_messages: Setting<Retention>,
    /// Audio bitrate; `null` for a text channel.
    #[serde(deserialize_with = "Option::deserialize")]
    pub bitrate: Option<Setting<Bitrate>>,
}

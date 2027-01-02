//! Messages added by protocol 17 for the settings of the channels (F604,
//! F611): the admins read them, set them and give them back.

use serde::{Deserialize, Serialize};

use crate::known::known_list;
use crate::types::binary::ImpactId;
use crate::types::explain::{AccessSubject, ExplainedActions};
use crate::types::ids::ChannelId;
use crate::types::settings::{ScopeSettings, SettingKey, SettingValue, SettingsScope};

/// Request on the settings of the channels, tagged by the `type` field;
/// carried by `ClientMessage::Settings`. For the admins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SettingsRequest {
    /// Asks for every setting of a scope; answer `settings`.
    FetchSettings {
        /// Server, category or channel.
        scope: SettingsScope,
    },
    /// Gives a scope a value of its own.
    SetSetting {
        /// Server, category or channel.
        scope: SettingsScope,
        /// Setting and its value: in JSON, the fields `setting`, then `action`
        /// and `roles`, or the field named like the setting.
        #[serde(flatten)]
        value: SettingValue,
        /// Identifier of the `impact` agreed to, told by
        /// `confirmation_required`; `null`: none. The field is required.
        #[serde(deserialize_with = "Option::deserialize")]
        confirmed: Option<ImpactId>,
    },
    /// Gives a setting back to what is above: the category or the server.
    ResetSetting {
        /// Category or channel.
        scope: SettingsScope,
        /// Setting: in JSON, the fields `setting`, and `action` for a list.
        #[serde(flatten)]
        key: SettingKey,
        /// Identifier of the `impact` agreed to, told by
        /// `confirmation_required`; `null`: none. The field is required.
        #[serde(deserialize_with = "Option::deserialize")]
        confirmed: Option<ImpactId>,
    },
    /// Gives every setting of a scope back to what is above.
    ResetSettings {
        /// Category or channel.
        scope: SettingsScope,
        /// Identifier of the `impact` agreed to, told by
        /// `confirmation_required`; `null`: none. The field is required.
        #[serde(deserialize_with = "Option::deserialize")]
        confirmed: Option<ImpactId>,
    },
    /// « See as »: asks what a role or a member may do in a channel, and why
    /// (F610); answer `access_explained`. Nothing changes, and nobody is told.
    ExplainAccess {
        /// Channel.
        channel_id: ChannelId,
        /// Role or member.
        subject: AccessSubject,
    },
}

/// Message of the server on the settings of the channels, tagged by the `type`
/// field; carried by `ServerMessage::Settings`. For the admins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SettingsEvent {
    /// Settings of a scope, in answer to `fetch_settings`.
    Settings {
        /// Server, category or channel.
        scope: SettingsScope,
        /// Its settings.
        settings: Box<ScopeSettings>,
    },
    /// Answer to `explain_access`.
    AccessExplained {
        /// Channel.
        channel_id: ChannelId,
        /// Role or member.
        subject: AccessSubject,
        /// Each action that exists there: yes or no, and why.
        #[serde(deserialize_with = "known_list")]
        actions: ExplainedActions,
    },
    /// Something changed in the settings of a scope, or in what it follows:
    /// what is open is to be read again.
    SettingsChanged,
}

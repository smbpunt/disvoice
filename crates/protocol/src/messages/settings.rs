//! Messages added by protocol 17 for the settings of the channels (F604,
//! F611): the admins read them, set them and give them back.

use serde::{Deserialize, Serialize};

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
    },
    /// Gives a setting back to what is above: the category or the server.
    ResetSetting {
        /// Category or channel.
        scope: SettingsScope,
        /// Setting: in JSON, the fields `setting`, and `action` for a list.
        #[serde(flatten)]
        key: SettingKey,
    },
    /// Gives every setting of a scope back to what is above.
    ResetSettings {
        /// Category or channel.
        scope: SettingsScope,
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
    /// Something changed in the settings of a scope, or in what it follows:
    /// what is open is to be read again.
    SettingsChanged,
}

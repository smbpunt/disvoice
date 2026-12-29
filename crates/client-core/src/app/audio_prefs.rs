//! Persisted audio settings (F20–F24, F60, F99, F100, F126, F144):
//! personal settings (interface sounds and their switches, activation mode, push-to-talk
//! key and microphone and headset shortcuts included) and per-user volumes, kept per server
//! since user identifiers are specific to each server.
//! The volumes of the call bar's voices (F182), of the music and of the player
//! of the videos (F526)
//! are there too.
//! Two display settings are added: the places of the windows of the
//! watched videos (F154, F464) and the advanced audio settings open or collapsed
//! (F146). Pure type, plus a thin file layer.
//!
//! Files from previous versions can be read back: the old
//! "Noise reduction" checkbox becomes "Standard" or "Disabled", and the
//! "Advanced" level falls back to "Standard" in a client built without
//! the `deepfilter` feature (F126, F128).

use std::collections::BTreeMap;
use std::path::Path;

use disvoice_protocol::UserId;
use serde::{Deserialize, Serialize};

use super::playback::ListenVolume;
use super::viewer_window::KeptWindows;
use super::voice_volume::VoiceVolume;
use crate::address::ServerAddress;
use crate::audio::{AudioSettings, CueSwitches, InputBinding, Toggle, UserVolume};
use crate::files::{Visibility, write_atomic};
use crate::i18n::{Lang, SettingsLabel};
use crate::input::Shortcuts;

/// Name of the audio settings file in the client folder.
pub(crate) const AUDIO_FILE: &str = "audio.json";

/// Local volumes of the users of a server (F24).
pub(crate) type Volumes = BTreeMap<UserId, UserVolume>;

/// Advanced audio settings of the "Audio and microphone" tab: collapsed or
/// open (F146). Collapsed by default, including for a file from a
/// previous version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Disclosure {
    /// Collapsed under "Show advanced settings".
    #[default]
    Collapsed,
    /// Open, with "Hide advanced settings".
    Expanded,
}

impl Disclosure {
    /// The other state.
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::Collapsed => Self::Expanded,
            Self::Expanded => Self::Collapsed,
        }
    }

    /// Label of the link in the interface language.
    pub fn toggle_text(self, lang: Lang) -> &'static str {
        SettingsLabel::AdvancedToggle(self).text(lang)
    }
}

/// Error reading or writing the audio settings.
#[derive(Debug, thiserror::Error)]
pub(crate) enum AudioPrefsError {
    /// Reading or writing the file.
    #[error("audio settings file: {0}")]
    Io(#[from] std::io::Error),
    /// Unreadable or out-of-bounds content.
    #[error("invalid audio settings: {0}")]
    Invalid(String),
}

/// Closed microphone alert (F446), on by default for all my servers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) struct UnheardPrefs {
    /// Off: neither sound nor blinking, and nothing is watched.
    pub(crate) alert: Toggle,
    /// Also when the push-to-talk key is not pressed.
    pub(crate) push_to_talk: Toggle,
}

/// The user's audio settings.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AudioPrefs {
    /// Personal settings; their per-user volumes stay empty,
    /// those of each server are in `volumes`.
    pub(crate) audio: AudioSettings,
    /// Switches of the interface sounds (F60, F357, F358): read by the
    /// model's rule only, never given to the audio engine.
    pub(crate) cues: CueSwitches,
    /// Closed microphone alert (F446).
    pub(crate) unheard: UnheardPrefs,
    /// Push-to-talk key (F100), as long as none is chosen: none.
    pub(crate) push_to_talk: Option<InputBinding>,
    /// Priority speaker key (F432), for all my servers; none by default.
    pub(crate) priority_speaker: Option<InputBinding>,
    /// Microphone and headset shortcuts (F143, F144); the system's by
    /// default, including for a file from a previous version.
    pub(crate) shortcuts: Shortcuts,
    /// Last places of the windows of the watched videos (F154, F464), kept
    /// from one launch to the next. Unreadable or absurd: no place kept,
    /// without losing the other settings.
    #[serde(deserialize_with = "lenient")]
    pub(crate) viewer_windows: KeptWindows,
    /// Advanced audio settings open or collapsed (F146), kept from one
    /// launch to the next. Unreadable: collapsed, without losing the other
    /// settings.
    #[serde(deserialize_with = "lenient")]
    pub(crate) advanced: Disclosure,
    /// Volume of the call bar's voices (F182), kept from one launch to
    /// the next. Unreadable or above 100%: 100%, without losing the
    /// other settings.
    #[serde(deserialize_with = "lenient")]
    pub(crate) voice_volume: VoiceVolume,
    /// My own volume of the music (F526), kept from one launch to the next.
    /// Unreadable, absent or above 100%: 50%.
    #[serde(deserialize_with = "lenient")]
    pub(crate) playback_volume: ListenVolume,
    /// The volume chosen in the player of YouTube (F526), which keeps nothing
    /// itself: given to the next one. Read back like that of the music.
    #[serde(deserialize_with = "lenient")]
    pub(crate) player_volume: ListenVolume,
    /// Volumes of each user, by server address.
    volumes: BTreeMap<String, Volumes>,
}

/// Field read back without making the file fail: an invalid value (for
/// the window place, zero or negative size, missing field; for
/// the advanced settings, anything other than `collapsed` or `expanded`; for
/// the interface settings, an unknown choice) gives the default value.
pub(crate) fn lenient<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

impl AudioPrefs {
    /// Volumes set on a server.
    pub(crate) fn volumes(&self, server: &ServerAddress) -> Volumes {
        self.volumes
            .get(&server.to_string())
            .cloned()
            .unwrap_or_default()
    }

    /// Volume of a user of a server (100% by default).
    pub(crate) fn volume(&self, server: &ServerAddress, user: UserId) -> UserVolume {
        self.volumes
            .get(&server.to_string())
            .and_then(|volumes| volumes.get(&user))
            .copied()
            .unwrap_or_default()
    }

    /// Sets the volume of a user of a server; 100% is not
    /// kept.
    pub(crate) fn set_volume(&mut self, server: &ServerAddress, user: UserId, volume: UserVolume) {
        let key = server.to_string();
        let volumes = self.volumes.entry(key.clone()).or_default();
        if volume == UserVolume::NORMAL {
            volumes.remove(&user);
        } else {
            volumes.insert(user, volume);
        }
        if volumes.is_empty() {
            self.volumes.remove(&key);
        }
    }

    /// Audio engine settings for the voice of a server (or without a
    /// server: microphone test).
    pub(crate) fn engine_settings(&self, server: Option<&ServerAddress>) -> AudioSettings {
        AudioSettings {
            user_volumes: server
                .map(|server| self.volumes(server))
                .unwrap_or_default(),
            ..self.audio.clone()
        }
    }

    /// Reads the settings back from the folder; default values if there are none.
    pub(crate) fn load(dir: &Path) -> Result<Self, AudioPrefsError> {
        let path = dir.join(AUDIO_FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path)?;
        let mut prefs: Self = serde_json::from_str(&text)
            .map_err(|error| AudioPrefsError::Invalid(error.to_string()))?;
        prefs.audio.user_volumes.clear();
        Ok(prefs)
    }

    /// Saves the settings in the folder.
    pub(crate) fn save(&self, dir: &Path) -> Result<(), AudioPrefsError> {
        let text = serde_json::to_string_pretty(self)
            .map_err(|error| AudioPrefsError::Invalid(error.to_string()))?;
        write_atomic(&dir.join(AUDIO_FILE), text.as_bytes(), Visibility::Default)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;

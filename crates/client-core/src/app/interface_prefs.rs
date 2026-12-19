//! Persisted interface settings (F161, F186, F216, F243, F267, F273, F288):
//! chosen theme and language, "Notify me when my messages are replied to",
//! download folder, "Play GIFs automatically", "Hide profile pictures"
//! (F301), "Go away automatically" and
//! its delay, "The close button minimizes to the notification area" and
//! "Start minimized" (F350, F355), storage alert banners
//! closed by server, and date of the
//! last visit, which is used only for the greeting sentence
//! (F167), kept in `interface.json` of the client folder. Tolerant
//! reading: an unknown value gives the default without losing
//! the other setting.
//! The applied theme and the displayed language are deduced from the choice and the
//! system by pure functions ([`ThemeChoice::resolve`],
//! [`LanguageChoice::resolve`](crate::i18n::LanguageChoice::resolve)).

use std::collections::BTreeMap;
use std::path::Path;

use disvoice_protocol::Timestamp;
use serde::{Deserialize, Serialize};

use super::audio_prefs::lenient;
use super::storage_alert::AlertClosings;
use crate::files::{Visibility, write_atomic};
use crate::i18n::LanguageChoice;
use crate::presence::{AutoAway, AwayDelay};

/// Name of the interface settings file in the client folder.
pub(crate) const INTERFACE_FILE: &str = "interface.json";

/// Light or dark appearance: the system's, or the one applied to the
/// client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Appearance {
    /// Clair.
    Light,
    /// Sombre.
    Dark,
}

/// Theme chosen in the settings (F161).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    /// The system's, followed when it changes (F162). Default.
    #[default]
    System,
    /// Clair.
    Light,
    /// Sombre.
    Dark,
}

impl ThemeChoice {
    /// All the choices, in display order.
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    /// Appearance applied for this choice and the system appearance.
    pub fn resolve(self, system: Appearance) -> Appearance {
        match self {
            Self::System => system,
            Self::Light => Appearance::Light,
            Self::Dark => Appearance::Dark,
        }
    }
}

/// "Notify me when my messages are replied to" (F216), checked by
/// default. Unchecked, a reply to one of my messages is neither highlighted,
/// nor counted, nor announced by a sound; a reply that mentions me
/// too remains a mention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReplyNotice {
    /// Replies notify me like a mention. Default.
    #[default]
    On,
    /// Replies are ordinary messages.
    Off,
}

impl ReplyNotice {
    /// The other choice: a click on the box.
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::On => Self::Off,
            Self::Off => Self::On,
        }
    }

    /// What `replies` unread replies count for: themselves if they
    /// notify me, nothing otherwise.
    pub(crate) fn counted(self, replies: u64) -> u64 {
        match self {
            Self::On => replies,
            Self::Off => 0,
        }
    }
}

/// "Play GIFs automatically" (F273), ticked by default: the GIFs of the
/// thread play by themselves. Unticked, one plays only under the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GifAutoplay {
    /// The GIFs of the thread play by themselves. Default.
    #[default]
    On,
    /// A GIF plays only under the pointer.
    Off,
}

impl GifAutoplay {
    /// The other choice: a click on the box.
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::On => Self::Off,
            Self::Off => Self::On,
        }
    }
}

/// "Hide profile pictures" (F301), unticked by default. Ticked, every
/// avatar shows its initials and no picture is fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ProfilePhotos {
    /// The pictures replace the initials. Default.
    #[default]
    Shown,
    /// Initials everywhere, nothing fetched.
    Hidden,
}

impl ProfilePhotos {
    /// The other choice: a click on the box.
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::Shown => Self::Hidden,
            Self::Hidden => Self::Shown,
        }
    }
}

/// "The close button minimizes to the notification area" (F350), checked
/// by default: closing the window hides it, the client stays connected.
/// Unchecked, closing the window quits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CloseToTray {
    /// The close button hides the window. Default.
    #[default]
    On,
    /// The close button quits.
    Off,
}

impl CloseToTray {
    /// The other choice: a click on the box.
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::On => Self::Off,
            Self::Off => Self::On,
        }
    }
}

/// "Start minimized" (F355), unchecked by default. Checked, a client
/// launched by the session starts without showing its window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StartMinimized {
    /// The window shows at every launch. Default.
    #[default]
    Off,
    /// Launched by the session, the client shows only its icon.
    On,
}

impl StartMinimized {
    /// The other choice: a click on the box.
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::On => Self::Off,
            Self::Off => Self::On,
        }
    }
}

/// Error reading or writing the interface settings.
#[derive(Debug, thiserror::Error)]
pub(crate) enum InterfacePrefsError {
    /// Reading or writing the file.
    #[error("fichier des réglages d'interface : {0}")]
    Io(#[from] std::io::Error),
    /// Unreadable content.
    #[error("réglages d'interface invalides : {0}")]
    Invalid(String),
}

/// The user's interface settings.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct InterfacePrefs {
    /// Chosen theme; unreadable: "System".
    #[serde(deserialize_with = "lenient")]
    pub(crate) theme: ThemeChoice,
    /// Chosen language; unreadable: "System".
    #[serde(deserialize_with = "lenient")]
    pub(crate) language: LanguageChoice,
    /// Last visit: launch, then closing (F167); unreadable or
    /// absent: none.
    #[serde(deserialize_with = "lenient")]
    pub(crate) last_visit: Option<Timestamp>,
    /// Notify me of replies (F216); unreadable or absent (file
    /// from before V1.5): checked.
    #[serde(deserialize_with = "lenient")]
    pub(crate) reply_notice: ReplyNotice,
    /// Download folder chosen (F243); absent: the system's Downloads
    /// folder.
    #[serde(deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub(crate) download_dir: Option<std::path::PathBuf>,
    /// Play GIFs automatically (F273); unreadable or absent (file from
    /// before V1.6 beta 3): ticked.
    #[serde(deserialize_with = "lenient")]
    pub(crate) gif_autoplay: GifAutoplay,
    /// "Hide profile pictures" (F301); unreadable or absent: unticked.
    #[serde(deserialize_with = "lenient")]
    pub(crate) profile_photos: ProfilePhotos,
    /// Go away automatically (F288); unreadable or absent: checked.
    #[serde(deserialize_with = "lenient")]
    pub(crate) auto_away: AutoAway,
    /// Idle time before going away (F288), in minutes; unreadable, absent or
    /// not a proposed delay: 15 minutes.
    #[serde(deserialize_with = "lenient")]
    pub(crate) away_delay: AwayDelay,
    /// The close button hides the window (F350); unreadable or absent:
    /// checked.
    #[serde(deserialize_with = "lenient")]
    pub(crate) close_to_tray: CloseToTray,
    /// Start minimized when launched by the session (F355); unreadable or
    /// absent: unchecked.
    #[serde(deserialize_with = "lenient")]
    pub(crate) start_minimized: StartMinimized,
    /// Storage alert banners closed (F267), by server address;
    /// unreadable or absent: none closed.
    #[serde(
        deserialize_with = "lenient",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub(crate) storage_alerts: AlertClosings,
}

impl InterfacePrefs {
    /// Reads the settings back from the folder: default values if there are
    /// none; error if the file is not a JSON object (the caller then takes
    /// the default values).
    pub(crate) fn load(dir: &Path) -> Result<Self, InterfacePrefsError> {
        let path = dir.join(INTERFACE_FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path)?;
        serde_json::from_str(&text).map_err(|error| InterfacePrefsError::Invalid(error.to_string()))
    }

    /// Reads the settings back from the folder; if unreadable, the default ones, without a
    /// banner: a lost appearance choice is redone in a click.
    pub(crate) fn load_or_default(dir: &Path) -> Self {
        Self::load(dir).unwrap_or_else(|error| {
            tracing::warn!("{error}: default interface settings");
            Self::default()
        })
    }

    /// Saves the settings in the folder.
    pub(crate) fn save(&self, dir: &Path) -> Result<(), InterfacePrefsError> {
        let text = serde_json::to_string_pretty(self)
            .map_err(|error| InterfacePrefsError::Invalid(error.to_string()))?;
        write_atomic(
            &dir.join(INTERFACE_FILE),
            text.as_bytes(),
            Visibility::Default,
        )?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "interface_prefs/tests.rs"]
mod tests;

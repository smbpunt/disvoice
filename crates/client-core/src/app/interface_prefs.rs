//! Persisted interface settings (F161, F186, F216, F243, F267, F273, F288):
//! chosen theme and language, "Notify me when my messages are replied to",
//! download folder, "Play GIFs automatically", "Go away automatically" and
//! its delay, storage alert banners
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
    /// Go away automatically (F288); unreadable or absent: checked.
    #[serde(deserialize_with = "lenient")]
    pub(crate) auto_away: AutoAway,
    /// Idle time before going away (F288), in minutes; unreadable, absent or
    /// not a proposed delay: 15 minutes.
    #[serde(deserialize_with = "lenient")]
    pub(crate) away_delay: AwayDelay,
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
mod tests {
    use super::*;

    /// F216: a file from before V1.5, without the box, reads without an error
    /// and the box is checked there; unchecked, it is kept.
    #[test]
    fn the_reply_notice_is_on_unless_saved_off() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(INTERFACE_FILE),
            r#"{"theme":"dark","language":"fr","last_visit":null}"#,
        )
        .unwrap();
        let read = InterfacePrefs::load(dir.path()).unwrap();
        assert_eq!(read.reply_notice, ReplyNotice::On);
        assert_eq!(read.theme, ThemeChoice::Dark);
        let off = InterfacePrefs {
            reply_notice: ReplyNotice::On.toggled(),
            ..read
        };
        off.save(dir.path()).unwrap();
        let text = std::fs::read_to_string(dir.path().join(INTERFACE_FILE)).unwrap();
        assert!(text.contains(r#""reply_notice": "off""#), "{text}");
        assert_eq!(InterfacePrefs::load(dir.path()).unwrap(), off);
    }

    /// F273: a file from before the setting, or with an unknown value,
    /// plays the GIFs; unticked, it is kept from one launch to the next.
    #[test]
    fn gifs_play_automatically_unless_saved_off() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(INTERFACE_FILE);
        std::fs::write(&path, r#"{"theme":"dark","reply_notice":"off"}"#).unwrap();
        let read = InterfacePrefs::load(dir.path()).unwrap();
        assert_eq!(read.gif_autoplay, GifAutoplay::On);
        let off = InterfacePrefs {
            gif_autoplay: GifAutoplay::On.toggled(),
            ..read
        };
        off.save(dir.path()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(r#""gif_autoplay": "off""#), "{text}");
        assert_eq!(InterfacePrefs::load(dir.path()).unwrap(), off);
        std::fs::write(&path, r#"{"gif_autoplay":"parfois"}"#).unwrap();
        assert_eq!(
            InterfacePrefs::load(dir.path()).unwrap().gif_autoplay,
            GifAutoplay::On
        );
    }

    #[test]
    fn the_theme_follows_the_choice_then_the_system() {
        use Appearance::{Dark, Light};
        assert_eq!(ThemeChoice::System.resolve(Light), Light);
        assert_eq!(ThemeChoice::System.resolve(Dark), Dark);
        assert_eq!(ThemeChoice::Light.resolve(Dark), Light);
        assert_eq!(ThemeChoice::Dark.resolve(Light), Dark);
    }

    /// F161, F186: the choices are kept from one launch to the next.
    #[test]
    fn choices_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            InterfacePrefs::load(dir.path()).unwrap(),
            InterfacePrefs::default(),
            "first launch: \"System\" everywhere"
        );
        let chosen = InterfacePrefs {
            theme: ThemeChoice::Light,
            language: LanguageChoice::En,
            last_visit: Some(Timestamp(1_796_161_200_000)),
            reply_notice: ReplyNotice::Off,
            download_dir: Some(dir.path().join("downloads")),
            gif_autoplay: GifAutoplay::Off,
            auto_away: AutoAway::Off,
            away_delay: AwayDelay::Minutes30,
            storage_alerts: AlertClosings::new(),
        };
        chosen.save(dir.path()).unwrap();
        assert_eq!(InterfacePrefs::load(dir.path()).unwrap(), chosen);
    }

    /// F267: a closed storage alert banner is kept by server from one
    /// launch to the next; unreadable, no banner is closed and the other
    /// settings stay.
    #[test]
    fn closed_alert_banners_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let mut prefs = InterfacePrefs::default();
        crate::app::storage_alert::close(
            &mut prefs.storage_alerts,
            "alpha.example:7000".into(),
            disvoice_protocol::AlertPercent::new(75).unwrap(),
            Timestamp(1_796_161_200_000),
        );
        prefs.save(dir.path()).unwrap();
        assert_eq!(InterfacePrefs::load(dir.path()).unwrap(), prefs);
        std::fs::write(
            dir.path().join(INTERFACE_FILE),
            r#"{"theme":"dark","storage_alerts":{"alpha.example:7000":{"at":1,"threshold":0}}}"#,
        )
        .unwrap();
        let read = InterfacePrefs::load(dir.path()).unwrap();
        assert!(read.storage_alerts.is_empty());
        assert_eq!(read.theme, ThemeChoice::Dark);
    }

    /// F288: both away settings are kept from one launch to the next; an
    /// unreadable value gives back its default (checked, 15 minutes) without
    /// losing the other settings.
    #[test]
    fn away_settings_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(INTERFACE_FILE);
        let first = InterfacePrefs::load(dir.path()).unwrap();
        assert_eq!(first.auto_away, AutoAway::On);
        assert_eq!(first.away_delay, AwayDelay::Minutes15);
        for delay in AwayDelay::ALL {
            let saved = InterfacePrefs {
                auto_away: AutoAway::Off,
                away_delay: delay,
                ..InterfacePrefs::default()
            };
            saved.save(dir.path()).unwrap();
            assert_eq!(InterfacePrefs::load(dir.path()).unwrap(), saved);
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(r#""auto_away": "off""#), "{text}");
        assert!(text.contains(r#""away_delay": 60"#), "{text}");
        std::fs::write(
            &path,
            r#"{"theme":"dark","auto_away":"parfois","away_delay":7}"#,
        )
        .unwrap();
        let read = InterfacePrefs::load(dir.path()).unwrap();
        assert_eq!(read.auto_away, AutoAway::On);
        assert_eq!(read.away_delay, AwayDelay::Minutes15);
        assert_eq!(read.theme, ThemeChoice::Dark);
        std::fs::write(&path, r#"{"auto_away":"off","away_delay":"5"}"#).unwrap();
        let read = InterfacePrefs::load(dir.path()).unwrap();
        assert_eq!(read.auto_away, AutoAway::Off);
        assert_eq!(read.away_delay, AwayDelay::Minutes15);
        std::fs::write(&path, "{ pas du json").unwrap();
        let fallback = InterfacePrefs::load_or_default(dir.path());
        assert_eq!(fallback.auto_away, AutoAway::On);
        assert_eq!(fallback.away_delay, AwayDelay::Minutes15);
    }

    /// An unknown value loses only that setting; a damaged
    /// file is reported, and the caller starts again from the default values.
    #[test]
    fn a_damaged_file_is_tolerated() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(INTERFACE_FILE);
        std::fs::write(
            &path,
            r#"{"theme":"violet","language":"en","last_visit":"hier","extra":1}"#,
        )
        .unwrap();
        let read = InterfacePrefs::load(dir.path()).unwrap();
        assert_eq!(read.theme, ThemeChoice::System);
        assert_eq!(read.language, LanguageChoice::En);
        assert_eq!(read.last_visit, None);
        std::fs::write(&path, "{ pas du json").unwrap();
        assert!(InterfacePrefs::load(dir.path()).is_err());
        assert_eq!(
            InterfacePrefs::load_or_default(dir.path()),
            InterfacePrefs::default()
        );
        std::fs::write(&path, r#"{"reply_notice":"parfois"}"#).unwrap();
        assert_eq!(
            InterfacePrefs::load(dir.path()).unwrap().reply_notice,
            ReplyNotice::On
        );
        std::fs::write(&path, r#"{"language":42}"#).unwrap();
        assert_eq!(
            InterfacePrefs::load(dir.path()).unwrap(),
            InterfacePrefs::default()
        );
    }
}

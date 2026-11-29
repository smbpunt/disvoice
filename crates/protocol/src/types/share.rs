//! Partage d'écran (F117 à F125) : droit de partager d'un canal, partages
//! en cours et plafond de débit.

use serde::{Deserialize, Serialize};

use crate::constants::{
    DEFAULT_VIDEO_BITRATE_KBPS, MAX_VIDEO_BITRATE_KBPS, MIN_VIDEO_BITRATE_KBPS,
};
use crate::error::ValidationError;
use crate::types::ids::{ChannelId, UserId};

/// Qui peut partager son écran dans un canal vocal (F119). En JSON :
/// `"everyone"`, `"admins"` ou `"nobody"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SharePolicy {
    /// Tout participant du canal ; valeur par défaut.
    #[default]
    Everyone,
    /// Les admins seulement.
    Admins,
    /// Personne.
    Nobody,
}

/// Ce qui est partagé. En JSON : `"screen"` ou `"window"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareSource {
    /// Un écran entier.
    Screen,
    /// Une fenêtre.
    Window,
}

/// Le partage porte-t-il du son (F122) ? En JSON : `"with_audio"` ou
/// `"silent"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareAudio {
    /// Avec le son du système ou de l'application.
    WithAudio,
    /// Sans son : le système ne sait pas le capturer.
    Silent,
}

/// Pourquoi un partage s'arrête (F119, F124). En JSON : `"stopped"`,
/// `"left_voice"`, `"not_allowed"` ou `"stopped_by_admin"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareStopReason {
    /// Le partageur l'a arrêté.
    Stopped,
    /// Le partageur a quitté le vocal : départ, déplacement, sortie ou
    /// déconnexion.
    LeftVoice,
    /// Le droit de partager du canal ne le permet plus.
    NotAllowed,
    /// Un admin l'a arrêté.
    StoppedByAdmin,
}

/// Débit maximal d'un partage, en kbit/s, de 1 000 à 20 000 (F125). En
/// JSON : un entier (ex. `8000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct VideoBitrate(u32);

impl VideoBitrate {
    /// Plafond par défaut : 8 000 kbit/s.
    pub const DEFAULT: VideoBitrate = VideoBitrate(DEFAULT_VIDEO_BITRATE_KBPS);

    /// Valide et construit un débit en kbit/s.
    pub fn from_kbps(kbps: u32) -> Result<Self, ValidationError> {
        if (MIN_VIDEO_BITRATE_KBPS..=MAX_VIDEO_BITRATE_KBPS).contains(&kbps) {
            Ok(Self(kbps))
        } else {
            Err(ValidationError::OutOfRange {
                field: "video_bitrate",
                min: MIN_VIDEO_BITRATE_KBPS.into(),
                max: MAX_VIDEO_BITRATE_KBPS.into(),
                actual: kbps.into(),
            })
        }
    }

    /// Débit en kbit/s.
    pub fn kbps(self) -> u32 {
        self.0
    }
}

impl Default for VideoBitrate {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl TryFrom<u32> for VideoBitrate {
    type Error = ValidationError;
    fn try_from(kbps: u32) -> Result<Self, Self::Error> {
        Self::from_kbps(kbps)
    }
}

impl From<VideoBitrate> for u32 {
    fn from(bitrate: VideoBitrate) -> u32 {
        bitrate.0
    }
}

/// Partage en cours dans un canal vocal (F120).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareInfo {
    /// Partageur.
    pub user_id: UserId,
    /// Canal vocal du partage.
    pub channel_id: ChannelId,
    /// Écran entier ou fenêtre.
    pub source: ShareSource,
    /// Avec ou sans son.
    pub audio: ShareAudio,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_bitrate_bounds() {
        assert!(VideoBitrate::from_kbps(999).is_err());
        assert!(VideoBitrate::from_kbps(1000).is_ok());
        assert!(VideoBitrate::from_kbps(20_000).is_ok());
        assert!(VideoBitrate::from_kbps(20_001).is_err());
        assert_eq!(VideoBitrate::default().kbps(), 8000);
        assert!(serde_json::from_str::<VideoBitrate>("50").is_err());
    }

    #[test]
    fn words_are_snake_case() {
        let words = serde_json::to_string(&(
            SharePolicy::Nobody,
            ShareAudio::WithAudio,
            ShareStopReason::StoppedByAdmin,
        ))
        .unwrap();
        assert_eq!(words, r#"["nobody","with_audio","stopped_by_admin"]"#);
        assert_eq!(SharePolicy::default(), SharePolicy::Everyone);
    }
}

//! Settings of the launcher kept from one launch to the next (F454): those of
//! the shares and those of the webcam, apart. Never which screen, window or
//! camera was chosen (F451, F453).

use disvoice_protocol::WebcamDefinition;
use serde::{Deserialize, Serialize};

use super::audio_prefs::lenient;
use crate::media::{Definition, ShareQuality, Smoothness};

/// "Share the sound" (F454), checked by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ShareSound {
    /// The sound of the source goes with its picture. Default.
    #[default]
    On,
    /// Picture alone.
    Off,
}

impl ShareSound {
    /// The other choice: a click on the switch.
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::On => Self::Off,
            Self::Off => Self::On,
        }
    }
}

/// Settings of the launcher, as the user chose them: a server that allows
/// less brings them down for itself, they are not changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct VideoPrefs {
    /// Definition of the shares; unreadable or absent: 1080p.
    #[serde(deserialize_with = "lenient")]
    pub(crate) definition: Definition,
    /// Their pace; unreadable or absent: 30 images per second.
    #[serde(deserialize_with = "lenient")]
    pub(crate) smoothness: Smoothness,
    /// Their sound; unreadable or absent: shared.
    #[serde(deserialize_with = "lenient")]
    pub(crate) sound: ShareSound,
    /// Definition of the webcam; unreadable or absent: 720p (F471).
    #[serde(deserialize_with = "webcam_definition")]
    pub(crate) webcam: WebcamDefinition,
}

impl Default for VideoPrefs {
    fn default() -> Self {
        Self {
            definition: Definition::default(),
            smoothness: Smoothness::default(),
            sound: ShareSound::default(),
            webcam: WebcamDefinition::DEFAULT,
        }
    }
}

impl VideoPrefs {
    /// Quality of the shares.
    pub(crate) fn quality(&self) -> ShareQuality {
        ShareQuality {
            definition: self.definition,
            smoothness: self.smoothness,
        }
    }

    pub(crate) fn set_quality(&mut self, quality: ShareQuality) {
        (self.definition, self.smoothness) = (quality.definition, quality.smoothness);
    }
}

fn webcam_definition<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<WebcamDefinition, D::Error> {
    let read: Option<WebcamDefinition> = lenient(deserializer)?;
    Ok(read.unwrap_or(WebcamDefinition::DEFAULT))
}

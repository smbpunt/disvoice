//! Personal audio settings (F20–F24, F60, F99, F126): bounded values,
//! validated at construction, and their serializable set to be
//! persisted by the interface.

use std::collections::BTreeMap;

use disvoice_protocol::UserId;
use serde::{Deserialize, Serialize};

use super::{AudioError, BoundedSetting};
use crate::i18n::{AudioLabel, Lang};

/// Microphone gain in decibels (F23), from -20 to +20 dB, 0 by default.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default, Serialize, Deserialize)]
#[serde(try_from = "f32", into = "f32")]
pub struct MicGain(f32);

impl MicGain {
    /// Gain minimal, en dB.
    pub const MIN_DB: f32 = -20.0;
    /// Gain maximal, en dB.
    pub const MAX_DB: f32 = 20.0;

    /// Builds a gain; refuses out-of-bounds or non-finite values.
    pub fn from_db(db: f32) -> Result<Self, AudioError> {
        if (Self::MIN_DB..=Self::MAX_DB).contains(&db) {
            Ok(Self(db))
        } else {
            Err(AudioError::OutOfRange(BoundedSetting::MicGain))
        }
    }

    /// Valeur en dB.
    pub fn db(self) -> f32 {
        self.0
    }

    /// Facteur multiplicatif correspondant.
    pub(crate) fn factor(self) -> f32 {
        10f32.powf(self.0 / 20.0)
    }
}

impl TryFrom<f32> for MicGain {
    type Error = AudioError;

    fn try_from(db: f32) -> Result<Self, AudioError> {
        Self::from_db(db)
    }
}

impl From<MicGain> for f32 {
    fn from(gain: MicGain) -> f32 {
        gain.0
    }
}

/// Voice activation threshold in dBFS (F20), from -70 to 0, -50 by default.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(try_from = "f32", into = "f32")]
pub struct VoiceThreshold(f32);

impl VoiceThreshold {
    /// Minimum threshold (the most sensitive), in dBFS.
    pub const MIN_DBFS: f32 = -70.0;
    /// Seuil maximal, en dBFS.
    pub const MAX_DBFS: f32 = 0.0;

    /// Builds a threshold; refuses out-of-bounds or non-finite values.
    pub fn from_dbfs(dbfs: f32) -> Result<Self, AudioError> {
        if (Self::MIN_DBFS..=Self::MAX_DBFS).contains(&dbfs) {
            Ok(Self(dbfs))
        } else {
            Err(AudioError::OutOfRange(BoundedSetting::VoiceThreshold))
        }
    }

    /// Valeur en dBFS.
    pub fn dbfs(self) -> f32 {
        self.0
    }
}

impl Default for VoiceThreshold {
    fn default() -> Self {
        Self(-50.0)
    }
}

impl TryFrom<f32> for VoiceThreshold {
    type Error = AudioError;

    fn try_from(dbfs: f32) -> Result<Self, AudioError> {
        Self::from_dbfs(dbfs)
    }
}

impl From<VoiceThreshold> for f32 {
    fn from(threshold: VoiceThreshold) -> f32 {
        threshold.0
    }
}

/// Volume of another user, local to the client (F24), from 0 to 200%.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub struct UserVolume(u16);

impl UserVolume {
    /// Volume maximal, en pourcentage.
    pub const MAX_PERCENT: u16 = 200;
    /// Volume normal (100 %).
    pub const NORMAL: Self = Self(100);

    /// Construit un volume ; refuse plus de 200 %.
    pub fn from_percent(percent: u16) -> Result<Self, AudioError> {
        if percent <= Self::MAX_PERCENT {
            Ok(Self(percent))
        } else {
            Err(AudioError::OutOfRange(BoundedSetting::UserVolume))
        }
    }

    /// Valeur en pourcentage.
    pub fn percent(self) -> u16 {
        self.0
    }

    /// Facteur multiplicatif correspondant.
    pub(crate) fn factor(self) -> f32 {
        f32::from(self.0) / 100.0
    }
}

impl Default for UserVolume {
    fn default() -> Self {
        Self::NORMAL
    }
}

impl TryFrom<u16> for UserVolume {
    type Error = AudioError;

    fn try_from(percent: u16) -> Result<Self, AudioError> {
        Self::from_percent(percent)
    }
}

impl From<UserVolume> for u16 {
    fn from(volume: UserVolume) -> u16 {
        volume.0
    }
}

/// Volume of the interface sounds (F60), from 0 to 100%, 50% by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub struct CueVolume(u16);

impl CueVolume {
    /// Volume maximal, en pourcentage.
    pub const MAX_PERCENT: u16 = 100;

    /// Construit un volume ; refuse plus de 100 %.
    pub fn from_percent(percent: u16) -> Result<Self, AudioError> {
        if percent <= Self::MAX_PERCENT {
            Ok(Self(percent))
        } else {
            Err(AudioError::OutOfRange(BoundedSetting::CueVolume))
        }
    }

    /// Valeur en pourcentage.
    pub fn percent(self) -> u16 {
        self.0
    }

    /// Facteur multiplicatif correspondant.
    pub(crate) fn factor(self) -> f32 {
        f32::from(self.0) / 100.0
    }
}

impl Default for CueVolume {
    fn default() -> Self {
        Self(50)
    }
}

impl TryFrom<u16> for CueVolume {
    type Error = AudioError;

    fn try_from(percent: u16) -> Result<Self, AudioError> {
        Self::from_percent(percent)
    }
}

impl From<CueVolume> for u16 {
    fn from(volume: CueVolume) -> u16 {
        volume.0
    }
}

/// Stage or function on or off (echo cancellation, F23; interface
/// sounds, F60).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Toggle {
    /// The stage processes the signal.
    #[default]
    On,
    /// The stage lets the signal through as is.
    Off,
}

/// Microphone activation mode (F20, F99).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Activation {
    /// The voice is transmitted when it exceeds the threshold.
    #[default]
    Voice,
    /// The voice is transmitted as long as the key is pressed, and 200 ms
    /// after (F102).
    PushToTalk,
}

impl Activation {
    /// The two modes, in display order.
    pub const ALL: [Activation; 2] = [Activation::Voice, Activation::PushToTalk];

    /// Label of the mode in French (debug export, F189);
    /// the interface uses [`Self::text`].
    pub fn label(self) -> &'static str {
        self.text(Lang::Fr)
    }

    /// Label of the mode in the interface language.
    pub fn text(self, lang: Lang) -> &'static str {
        AudioLabel::Activation(self).text(lang)
    }
}

/// Noise reduction level (F126). "Advanced" (DeepFilterNet) exists
/// only in a client built with the `deepfilter` feature: without it, a read-back
/// `advanced` setting falls back to "Standard" (F128). The old setting
/// enabled (`on`) becomes "Standard", the old setting disabled (`off`)
/// stays "Disabled".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoiseReduction {
    /// Le signal passe tel quel.
    Off,
    /// RNNoise.
    #[default]
    #[serde(alias = "on")]
    #[cfg_attr(not(feature = "deepfilter"), serde(alias = "advanced"))]
    Standard,
    /// DeepFilterNet 3: filters better, but adds 30 ms of latency.
    #[cfg(feature = "deepfilter")]
    Advanced,
}

impl NoiseReduction {
    /// The levels offered by this client, in display order.
    #[cfg(feature = "deepfilter")]
    pub const AVAILABLE: &'static [NoiseReduction] = &[
        NoiseReduction::Off,
        NoiseReduction::Standard,
        NoiseReduction::Advanced,
    ];

    /// The levels offered by this client, in display order.
    #[cfg(not(feature = "deepfilter"))]
    pub const AVAILABLE: &'static [NoiseReduction] =
        &[NoiseReduction::Off, NoiseReduction::Standard];

    /// Label of the level in French (debug export, F189);
    /// the interface uses [`Self::text`].
    pub fn label(self) -> &'static str {
        self.text(Lang::Fr)
    }

    /// Label of the level in the interface language.
    pub fn text(self, lang: Lang) -> &'static str {
        AudioLabel::Noise(self).text(lang)
    }

    /// Warning to show under the levels when this one is
    /// offered (F126: "Advanced" may add latency), in the
    /// interface language.
    #[cfg_attr(not(feature = "deepfilter"), allow(unused_variables))]
    pub fn caveat_text(self, lang: Lang) -> Option<&'static str> {
        match self {
            Self::Off | Self::Standard => None,
            #[cfg(feature = "deepfilter")]
            Self::Advanced => Some(AudioLabel::AdvancedCaveat.text(lang)),
        }
    }
}

/// Microphone and headset (F21). A muted headset also mutes the microphone: there is
/// no "headset muted, microphone open" state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MuteState {
    /// Microphone and headset open.
    #[default]
    Open,
    /// Microphone muted, others still heard.
    MicMuted,
    /// Headset muted: nothing is heard and the microphone is muted.
    Deafened,
}

impl MuteState {
    /// Is the microphone transmitted?
    pub fn transmits(self) -> bool {
        match self {
            Self::Open => true,
            Self::MicMuted | Self::Deafened => false,
        }
    }

    /// Are the others heard?
    pub fn plays(self) -> bool {
        match self {
            Self::Open | Self::MicMuted => true,
            Self::Deafened => false,
        }
    }
}

/// Device chosen (F22): the system's or a specific device,
/// designated by the stable identifier returned by
/// [`super::AudioEngine::input_devices`] or
/// [`super::AudioEngine::output_devices`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type", content = "id")]
pub enum DeviceChoice {
    /// System default device.
    #[default]
    SystemDefault,
    /// Device designated by its identifier.
    Device(String),
}

/// Set of personal audio settings, serializable to be persisted
/// by the interface.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    /// Input device (F22).
    pub input: DeviceChoice,
    /// Output device (F22).
    pub output: DeviceChoice,
    /// Voice activation threshold (F20).
    pub threshold: VoiceThreshold,
    /// Microphone gain (F23).
    pub gain: MicGain,
    /// Microphone activation mode (F99).
    pub activation: Activation,
    /// Noise reduction (F126); the field's old name is accepted.
    #[serde(alias = "noise_suppression")]
    pub noise_reduction: NoiseReduction,
    /// Echo cancellation (F23).
    pub echo_cancellation: Toggle,
    /// Microphone and headset (F21).
    pub mute: MuteState,
    /// Interface sounds of the voice channel (F58, F60).
    pub cues: Toggle,
    /// Volume of the interface sounds (F60).
    pub cue_volume: CueVolume,
    /// Per-user volume of the server where one speaks (F24); absent:
    /// 100%. The identifiers being specific to a server, the interface
    /// keeps one table per server.
    pub user_volumes: BTreeMap<UserId, UserVolume>,
    /// Volume of the watched share (F123), separate from that of the voices.
    pub share_volume: UserVolume,
}

impl AudioSettings {
    /// Volume of a user (100% if not set).
    pub fn user_volume(&self, user: UserId) -> UserVolume {
        self.user_volumes.get(&user).copied().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;

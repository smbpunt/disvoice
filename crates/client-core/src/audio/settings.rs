//! Réglages audio personnels (F20–F24, F60) : valeurs bornées, validées à la
//! construction, et leur ensemble sérialisable pour être persisté par
//! l'interface.

use std::collections::BTreeMap;

use disvoice_protocol::UserId;
use serde::{Deserialize, Serialize};

use super::AudioError;

/// Gain du micro en décibels (F23), de -20 à +20 dB, 0 par défaut.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default, Serialize, Deserialize)]
#[serde(try_from = "f32", into = "f32")]
pub struct MicGain(f32);

impl MicGain {
    /// Gain minimal, en dB.
    pub const MIN_DB: f32 = -20.0;
    /// Gain maximal, en dB.
    pub const MAX_DB: f32 = 20.0;

    /// Construit un gain ; refuse les valeurs hors bornes ou non finies.
    pub fn from_db(db: f32) -> Result<Self, AudioError> {
        if (Self::MIN_DB..=Self::MAX_DB).contains(&db) {
            Ok(Self(db))
        } else {
            Err(AudioError::OutOfRange("gain du micro"))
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

/// Seuil d'activation vocale en dBFS (F20), de -70 à 0, -50 par défaut.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(try_from = "f32", into = "f32")]
pub struct VoiceThreshold(f32);

impl VoiceThreshold {
    /// Seuil minimal (le plus sensible), en dBFS.
    pub const MIN_DBFS: f32 = -70.0;
    /// Seuil maximal, en dBFS.
    pub const MAX_DBFS: f32 = 0.0;

    /// Construit un seuil ; refuse les valeurs hors bornes ou non finies.
    pub fn from_dbfs(dbfs: f32) -> Result<Self, AudioError> {
        if (Self::MIN_DBFS..=Self::MAX_DBFS).contains(&dbfs) {
            Ok(Self(dbfs))
        } else {
            Err(AudioError::OutOfRange("seuil d'activation vocale"))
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

/// Volume d'un autre utilisateur, local au client (F24), de 0 à 200 %.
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
            Err(AudioError::OutOfRange("volume d'un utilisateur"))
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

/// Volume des sons d'interface (F60), de 0 à 100 %, 50 % par défaut.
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
            Err(AudioError::OutOfRange("volume des sons d'interface"))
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

/// Étage ou fonction activé ou non (réduction de bruit, annulation d'écho,
/// F23 ; sons d'interface, F60).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Toggle {
    /// L'étage traite le signal.
    #[default]
    On,
    /// L'étage laisse passer le signal tel quel.
    Off,
}

/// Micro et casque (F21). Le casque coupé coupe aussi le micro : il n'existe
/// pas d'état « casque coupé, micro ouvert ».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MuteState {
    /// Micro et casque ouverts.
    #[default]
    Open,
    /// Micro coupé, on entend toujours les autres.
    MicMuted,
    /// Casque coupé : on n'entend plus rien et le micro est coupé.
    Deafened,
}

impl MuteState {
    /// Le micro est-il transmis ?
    pub fn transmits(self) -> bool {
        match self {
            Self::Open => true,
            Self::MicMuted | Self::Deafened => false,
        }
    }

    /// Entend-on les autres ?
    pub fn plays(self) -> bool {
        match self {
            Self::Open | Self::MicMuted => true,
            Self::Deafened => false,
        }
    }
}

/// Périphérique choisi (F22) : celui du système ou un périphérique précis,
/// désigné par l'identifiant stable rendu par
/// [`super::AudioEngine::input_devices`] ou
/// [`super::AudioEngine::output_devices`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type", content = "id")]
pub enum DeviceChoice {
    /// Périphérique par défaut du système.
    #[default]
    SystemDefault,
    /// Périphérique désigné par son identifiant.
    Device(String),
}

/// Ensemble des réglages audio personnels, sérialisable pour être persisté
/// par l'interface.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    /// Périphérique d'entrée (F22).
    pub input: DeviceChoice,
    /// Périphérique de sortie (F22).
    pub output: DeviceChoice,
    /// Seuil d'activation vocale (F20).
    pub threshold: VoiceThreshold,
    /// Gain du micro (F23).
    pub gain: MicGain,
    /// Réduction de bruit (F23).
    pub noise_suppression: Toggle,
    /// Annulation d'écho (F23).
    pub echo_cancellation: Toggle,
    /// Micro et casque (F21).
    pub mute: MuteState,
    /// Sons d'interface du canal vocal (F58, F60).
    pub cues: Toggle,
    /// Volume des sons d'interface (F60).
    pub cue_volume: CueVolume,
    /// Volume par utilisateur du serveur où l'on parle (F24) ; absent :
    /// 100 %. Les identifiants étant propres à un serveur, l'interface
    /// garde une table par serveur.
    pub user_volumes: BTreeMap<UserId, UserVolume>,
}

impl AudioSettings {
    /// Volume d'un utilisateur (100 % s'il n'a pas été réglé).
    pub fn user_volume(&self, user: UserId) -> UserVolume {
        self.user_volumes.get(&user).copied().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_values_are_checked_at_construction() {
        assert!(MicGain::from_db(20.0).is_ok());
        assert!(MicGain::from_db(20.5).is_err());
        assert!(MicGain::from_db(f32::NAN).is_err());
        assert!(VoiceThreshold::from_dbfs(-70.0).is_ok());
        assert!(VoiceThreshold::from_dbfs(1.0).is_err());
        assert!(UserVolume::from_percent(200).is_ok());
        assert!(UserVolume::from_percent(201).is_err());
        assert!(CueVolume::from_percent(100).is_ok());
        assert!(CueVolume::from_percent(101).is_err());
        assert_eq!(CueVolume::from_percent(25).unwrap().factor(), 0.25);
        assert_eq!(UserVolume::from_percent(50).unwrap().factor(), 0.5);
        assert!((MicGain::from_db(6.0).unwrap().factor() - 1.995).abs() < 0.01);
    }

    #[test]
    fn deafened_also_mutes_the_microphone() {
        assert!(MuteState::Open.transmits() && MuteState::Open.plays());
        assert!(!MuteState::MicMuted.transmits() && MuteState::MicMuted.plays());
        assert!(!MuteState::Deafened.transmits() && !MuteState::Deafened.plays());
    }

    #[test]
    fn settings_round_trip_and_reject_invalid_values() {
        let mut settings = AudioSettings {
            input: DeviceChoice::Device("CoreAudio:micro".into()),
            gain: MicGain::from_db(-3.5).unwrap(),
            noise_suppression: Toggle::Off,
            mute: MuteState::Deafened,
            cues: Toggle::Off,
            cue_volume: CueVolume::from_percent(80).unwrap(),
            ..AudioSettings::default()
        };
        let user = UserId::new(7).unwrap();
        settings
            .user_volumes
            .insert(user, UserVolume::from_percent(150).unwrap());
        let text = serde_json::to_string(&settings).unwrap();
        let back: AudioSettings = serde_json::from_str(&text).unwrap();
        assert_eq!(back, settings);
        assert_eq!(back.user_volume(user).percent(), 150);
        assert_eq!(
            back.user_volume(UserId::new(8).unwrap()),
            UserVolume::NORMAL
        );

        let invalid = text.replace("\"7\":150", "\"7\":250");
        assert_ne!(invalid, text);
        assert!(serde_json::from_str::<AudioSettings>(&invalid).is_err());
        let partial: AudioSettings = serde_json::from_str("{\"mute\":\"mic_muted\"}").unwrap();
        assert_eq!(partial.mute, MuteState::MicMuted);
        assert_eq!(partial.threshold, VoiceThreshold::default());
        assert_eq!(partial.cues, Toggle::On);
        assert_eq!(partial.cue_volume, CueVolume::default());
        assert!(serde_json::from_str::<AudioSettings>("{\"cue_volume\":101}").is_err());
    }
}

//! Réglages audio personnels (F20–F24, F60, F99, F126) : valeurs bornées,
//! validées à la construction, et leur ensemble sérialisable pour être
//! persisté par l'interface.

use std::collections::BTreeMap;

use disvoice_protocol::UserId;
use serde::{Deserialize, Serialize};

use super::{AudioError, BoundedSetting};
use crate::i18n::{AudioLabel, Lang};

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

/// Étage ou fonction activé ou non (annulation d'écho, F23 ; sons
/// d'interface, F60).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Toggle {
    /// L'étage traite le signal.
    #[default]
    On,
    /// L'étage laisse passer le signal tel quel.
    Off,
}

/// Mode d'activation du micro (F20, F99).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Activation {
    /// La voix est transmise quand elle dépasse le seuil.
    #[default]
    Voice,
    /// La voix est transmise tant que la touche est enfoncée, et 200 ms
    /// après (F102).
    PushToTalk,
}

impl Activation {
    /// Les deux modes, dans l'ordre d'affichage.
    pub const ALL: [Activation; 2] = [Activation::Voice, Activation::PushToTalk];

    /// Libellé du mode en français (export de débogage, F189) ;
    /// l'interface prend [`Self::text`].
    pub fn label(self) -> &'static str {
        self.text(Lang::Fr)
    }

    /// Libellé du mode dans la langue de l'interface.
    pub fn text(self, lang: Lang) -> &'static str {
        AudioLabel::Activation(self).text(lang)
    }
}

/// Niveau de réduction de bruit (F126). « Avancée » (DeepFilterNet) n'existe
/// que dans un client construit avec la feature `deepfilter` : sans elle, un
/// réglage `advanced` relu retombe sur « Standard » (F128). L'ancien réglage
/// activé (`on`) devient « Standard », l'ancien réglage désactivé (`off`)
/// reste « Désactivée ».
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
    /// DeepFilterNet 3 : filtre mieux, mais ajoute 30 ms de latence.
    #[cfg(feature = "deepfilter")]
    Advanced,
}

impl NoiseReduction {
    /// Les niveaux proposés par ce client, dans l'ordre d'affichage.
    #[cfg(feature = "deepfilter")]
    pub const AVAILABLE: &'static [NoiseReduction] = &[
        NoiseReduction::Off,
        NoiseReduction::Standard,
        NoiseReduction::Advanced,
    ];

    /// Les niveaux proposés par ce client, dans l'ordre d'affichage.
    #[cfg(not(feature = "deepfilter"))]
    pub const AVAILABLE: &'static [NoiseReduction] =
        &[NoiseReduction::Off, NoiseReduction::Standard];

    /// Libellé du niveau en français (export de débogage, F189) ;
    /// l'interface prend [`Self::text`].
    pub fn label(self) -> &'static str {
        self.text(Lang::Fr)
    }

    /// Libellé du niveau dans la langue de l'interface.
    pub fn text(self, lang: Lang) -> &'static str {
        AudioLabel::Noise(self).text(lang)
    }

    /// Mise en garde à afficher sous les niveaux quand celui-ci est
    /// proposé (F126 : « Avancée » peut ajouter de la latence), en
    /// français ; l'interface prend [`Self::caveat_text`].
    pub fn caveat(self) -> Option<&'static str> {
        self.caveat_text(Lang::Fr)
    }

    /// Mise en garde dans la langue de l'interface.
    #[cfg_attr(not(feature = "deepfilter"), allow(unused_variables))]
    pub fn caveat_text(self, lang: Lang) -> Option<&'static str> {
        match self {
            Self::Off | Self::Standard => None,
            #[cfg(feature = "deepfilter")]
            Self::Advanced => Some(AudioLabel::AdvancedCaveat.text(lang)),
        }
    }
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
    /// Mode d'activation du micro (F99).
    pub activation: Activation,
    /// Réduction de bruit (F126) ; l'ancien nom du champ est repris.
    #[serde(alias = "noise_suppression")]
    pub noise_reduction: NoiseReduction,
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
    /// Volume du partage regardé (F123), à part de celui des voix.
    pub share_volume: UserVolume,
}

impl AudioSettings {
    /// Volume d'un utilisateur (100 % s'il n'a pas été réglé).
    pub fn user_volume(&self, user: UserId) -> UserVolume {
        self.user_volumes.get(&user).copied().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;

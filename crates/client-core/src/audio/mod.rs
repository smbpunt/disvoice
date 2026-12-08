//! Chaîne audio du client, indépendante du transport.
//!
//! Émission : capture → gain → annulation d'écho → réduction de bruit →
//! porte du micro (activation vocale ou push-to-talk) → Opus →
//! [`OutgoingFrame`]. Réception :
//! [`IncomingFrame`] → tampon de gigue par locuteur → Opus (avec masquage
//! des pertes) → volume par utilisateur → mixage (avec les sons
//! d'interface, joués localement) → lecture.
//!
//! En interne, tout est mono à 48 kHz, en blocs de 10 ms (annulation d'écho,
//! réduction de bruit, détection de voix) et en trames de 20 ms (Opus).
//! Chaque étage est un petit type testable seul ; [`AudioEngine`] les
//! assemble sur un thread de traitement, relié aux rappels temps réel des
//! périphériques par des tampons circulaires sans verrou.

mod capture;
mod clock;
pub(crate) mod codec;
mod cpal_device;
mod cue;
#[cfg(feature = "share")]
mod cue_output;
mod denoise;
mod device;
mod echo;
mod engine;
#[cfg(test)]
pub(crate) mod fake_device;
mod gain;
mod gate;
mod jitter;
mod level;
mod mic_test;
mod mixer;
mod playback;
mod resample;
mod settings;
#[cfg(test)]
pub(crate) mod test_signals;
mod vad;
mod worker;

#[cfg(test)]
pub(crate) use crate::input::{FakeInput, InputEvent, KeyName, KeyPosition};
#[cfg(feature = "share")]
pub use crate::input::{InputBinding, InputError, InputListener, KeyState, MouseButton};
pub use cue::CueKind;
#[cfg(test)]
pub(crate) use cue::{CUE_SAMPLES, waveform};
#[cfg(feature = "share")]
pub(crate) use cue_output::LoneCue;
pub(crate) use denoise::NoiseStatus;
#[cfg(feature = "deepfilter")]
pub use denoise::{DeepFilter, HostedDeepFilter};
pub use device::DeviceInfo;
#[cfg(feature = "share")]
pub(crate) use device::Devices;
#[cfg(test)]
pub(crate) use device::{CaptureSink, PlaybackSource};
pub use engine::{AudioEngine, VoiceLink};
#[cfg(feature = "share")]
pub(crate) use engine::{list_devices, system_devices};
#[cfg(feature = "share")]
pub(crate) use gate::AdminMute;
pub use level::Level;
#[cfg(feature = "share")]
pub(crate) use mic_test::MicTestAction;
#[cfg(feature = "share")]
pub use mic_test::MicTestPhase;
pub use settings::{
    Activation, AudioSettings, CueVolume, DeviceChoice, MicGain, MuteState, NoiseReduction, Toggle,
    UserVolume, VoiceThreshold,
};

use crate::voice::{IncomingFrame, OutgoingFrame, SAMPLES_PER_FRAME};

/// Fréquence d'échantillonnage interne.
pub(crate) const SAMPLE_RATE: u32 = 48_000;

/// Échantillons d'un bloc de 10 ms.
pub(crate) const BLOCK_SAMPLES: usize = 480;

/// Échantillons d'une trame Opus de 20 ms.
pub(crate) const FRAME_SAMPLES: usize = SAMPLES_PER_FRAME as usize;

/// Réglage audio borné, nommé quand une valeur sort de ses bornes ; son
/// nom, en français, est celui des journaux.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BoundedSetting {
    /// Gain du micro.
    #[error("gain du micro")]
    MicGain,
    /// Seuil d'activation vocale.
    #[error("seuil d'activation vocale")]
    VoiceThreshold,
    /// Volume d'un utilisateur.
    #[error("volume d'un utilisateur")]
    UserVolume,
    /// Volume des sons d'interface.
    #[error("volume des sons d'interface")]
    CueVolume,
    /// Débit Opus.
    #[error("débit")]
    Bitrate,
}

/// Erreur de la chaîne audio.
#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    /// Réglage hors de ses bornes.
    #[error("valeur hors bornes : {0}")]
    OutOfRange(BoundedSetting),
    /// Périphérique demandé absent.
    #[error("périphérique audio introuvable : {0}")]
    UnknownDevice(String),
    /// Erreur du système audio (ouverture, format, flux).
    #[error("périphérique audio : {0}")]
    Device(String),
    /// Erreur Opus.
    #[error("Opus : {0}")]
    Codec(String),
    /// Erreur du module d'annulation d'écho.
    #[error("annulation d'écho : {0}")]
    Echo(String),
    /// Erreur du réducteur de bruit (chargement du modèle « Avancée »).
    #[error("réduction de bruit : {0}")]
    Denoise(String),
    /// Le moteur audio est arrêté.
    #[error("moteur audio arrêté")]
    Stopped,
}

impl AudioError {
    pub(crate) fn device(error: impl std::fmt::Display) -> Self {
        Self::Device(error.to_string())
    }

    pub(crate) fn codec(error: impl std::fmt::Display) -> Self {
        Self::Codec(error.to_string())
    }

    pub(crate) fn echo(error: impl std::fmt::Display) -> Self {
        Self::Echo(error.to_string())
    }

    #[cfg(feature = "deepfilter")]
    pub(crate) fn denoise(error: impl std::fmt::Display) -> Self {
        Self::Denoise(error.to_string())
    }
}

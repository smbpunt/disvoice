//! Client audio chain, independent of the transport.
//!
//! Transmit: capture → gain → echo cancellation → noise reduction →
//! microphone gate (voice activation or push-to-talk) → Opus →
//! [`OutgoingFrame`]. Receive:
//! [`IncomingFrame`] → per-speaker jitter buffer → Opus (with loss
//! concealment) → fade under a priority speaker → per-user volume → mixing
//! (with the interface sounds, played locally) → playback.
//!
//! Internally, everything is mono at 48 kHz, in 10 ms blocks (echo cancellation,
//! noise reduction, voice detection) and in 20 ms frames (Opus).
//! Each stage is a small type testable on its own; [`AudioEngine`]
//! assembles them on a processing thread, linked to the real-time callbacks
//! of the devices by lock-free ring buffers.

mod capture;
mod clock;
pub(crate) mod codec;
mod cpal_device;
mod cue;
#[cfg(feature = "share")]
mod cue_output;
mod denoise;
mod device;
mod duck;
mod echo;
mod engine;
#[cfg(test)]
pub(crate) mod fake_device;
mod gain;
mod gate;
mod input_ring;
mod jitter;
mod level;
mod mic_test;
mod mixer;
mod music;
mod playback;
mod reopen;
mod resample;
mod settings;
mod shares;
#[cfg(all(test, feature = "share"))]
mod test_buffers;
#[cfg(test)]
pub(crate) mod test_signals;
mod unheard;
mod vad;
mod worker;

#[cfg(test)]
pub(crate) use crate::input::{FakeInput, InputEvent, KeyName, KeyPosition};
#[cfg(feature = "share")]
pub use crate::input::{InputBinding, InputError, InputListener, MicKeys, MouseButton};
pub(crate) use cue::CueSwitches;
#[cfg(test)]
pub(crate) use cue::{CUE_SAMPLES, waveform};
pub use cue::{CueCategory, CueKind};
#[cfg(feature = "share")]
pub(crate) use cue_output::LoneCue;
pub(crate) use denoise::NoiseStatus;
#[cfg(feature = "deepfilter")]
pub use denoise::{DeepFilter, HostedDeepFilter};
pub use device::DeviceInfo;
#[cfg(feature = "share")]
pub(crate) use device::Devices;
#[cfg(test)]
pub(crate) use device::PlaybackSource;
#[cfg(feature = "share")]
pub(crate) use duck::Duck;
pub use engine::{AudioEngine, VoiceLink};
#[cfg(feature = "share")]
pub(crate) use engine::{list_devices, system_devices};
#[cfg(feature = "share")]
pub(crate) use gate::{AdminMute, PriorityRight, PriorityVoice};
#[cfg(test)]
pub(crate) use input_ring::CaptureSink;
pub use level::Level;
#[cfg(feature = "share")]
pub(crate) use mic_test::MicTestAction;
#[cfg(feature = "share")]
pub use mic_test::MicTestPhase;
#[cfg(feature = "share")]
pub(crate) use music::ListenVolume;
#[cfg(all(test, feature = "share"))]
pub(crate) use music::MUSIC_FULL_LEVEL;
pub use settings::{
    Activation, AudioSettings, CueVolume, DeviceChoice, MicGain, MuteState, NoiseReduction, Toggle,
    UserVolume, VoiceThreshold,
};
#[cfg(feature = "share")]
pub(crate) use shares::HeardShares;
#[cfg(feature = "share")]
pub(crate) use unheard::{Company, UnheardSettings};

use crate::voice::{IncomingFrame, OutgoingFrame, SAMPLES_PER_FRAME};

/// Internal sampling rate.
pub(crate) const SAMPLE_RATE: u32 = 48_000;

/// Samples of a 10 ms block.
pub(crate) const BLOCK_SAMPLES: usize = 480;

/// Samples of a 20 ms Opus frame.
pub(crate) const FRAME_SAMPLES: usize = SAMPLES_PER_FRAME as usize;

/// Bounded audio setting, named when a value goes out of its bounds; its
/// name, in French, is the one of the logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BoundedSetting {
    /// Microphone gain.
    #[error("gain du micro")]
    MicGain,
    /// Voice activation threshold.
    #[error("seuil d'activation vocale")]
    VoiceThreshold,
    /// Volume of a user.
    #[error("volume d'un utilisateur")]
    UserVolume,
    /// Volume of the interface sounds.
    #[error("volume des sons d'interface")]
    CueVolume,
    /// Opus bitrate.
    #[error("débit")]
    Bitrate,
}

/// Audio chain error.
#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    /// Setting out of its bounds.
    #[error("valeur hors bornes : {0}")]
    OutOfRange(BoundedSetting),
    /// Requested device absent.
    #[error("périphérique audio introuvable : {0}")]
    UnknownDevice(String),
    /// Audio system error (opening, format, stream).
    #[error("périphérique audio : {0}")]
    Device(String),
    /// Erreur Opus.
    #[error("Opus : {0}")]
    Codec(String),
    /// Echo cancellation module error.
    #[error("annulation d'écho : {0}")]
    Echo(String),
    /// Noise reducer error (loading the "Advanced" model).
    #[error("réduction de bruit : {0}")]
    Denoise(String),
    /// The audio engine is stopped.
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

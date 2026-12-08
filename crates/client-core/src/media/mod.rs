//! Chaîne de partage d'écran du client (F117, F120–F123), sans interface et
//! sans code propre à un système : capture et codecs passent par les traits
//! de [`traits`](ScreenSource), implémentés par `crates/platform` et par des
//! faux de test.
//!
//! Partage émis : source → images NV12 → fil d'encodage H.264 (débit et
//! rythme selon le plafond et l'estimation de bande passante) → session `screen` ; son du partage → Opus
//! stéréo 128 kbit/s → même session. Partage regardé : session `screen` →
//! images à décoder (à partir d'une image clé) → fil de décodage → dernière
//! image ([`LatestFrame`]) ; son → moteur audio ([`crate::VoiceLink::share`]),
//! joué à son propre volume.
//!
//! Disponible avec la feature `share` (par défaut) ; le MCP et le bot s'en
//! passent.

mod backend;
mod bgra;
#[cfg(test)]
pub(crate) mod fake;
#[cfg(test)]
pub(crate) mod fake_backend;
mod frame;
mod pacing;
mod screen;
mod sender;
pub(crate) mod share;
mod traits;
mod viewer;

#[cfg(test)]
mod tests;

pub use backend::{
    PickDone, PickError, PickedShare, ScreenName, ShareSupport, SourceKey, SourceOption,
    SourcePicker, SourceTitle, UnavailableReason, VideoCodecs,
};
pub use frame::{ColorRange, EncodedFrame, FrameKind, FrameSize, MAX_DIMENSION, VideoFrame};
pub use pacing::{Definition, EncoderTarget, ShareQuality, Smoothness};
pub use screen::ScreenShare;
#[cfg(test)]
pub(crate) use screen::lose;
pub use sender::{PreparedShare, SendState, ShareInputs};
pub use traits::{
    CaptureRequest, Delivery, FrameSink, ScreenSource, ShareAudioSink, ShareAudioSource,
    VideoDecoder, VideoEncoder,
};
pub use viewer::LatestFrame;

use crate::audio::AudioError;
use crate::voice::VoiceError;

/// Erreur de la chaîne de partage.
#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    /// Image mal formée (dimensions, taille des plans).
    #[error("image invalide : {0}")]
    InvalidFrame(&'static str),
    /// Fonction indisponible sur ce système, ou refusée (autorisation).
    #[error("indisponible : {0}")]
    Unavailable(String),
    /// Erreur de l'encodeur ou du décodeur vidéo.
    #[error("codec vidéo : {0}")]
    Codec(String),
    /// Erreur du codec du son du partage.
    #[error(transparent)]
    Audio(#[from] AudioError),
    /// Erreur de la session `screen`.
    #[error(transparent)]
    Transport(#[from] VoiceError),
    /// Un partage est déjà en cours dans cette session.
    #[error("un partage est déjà en cours")]
    AlreadySharing,
    /// La chaîne est arrêtée.
    #[error("chaîne de partage arrêtée")]
    Stopped,
}

impl MediaError {
    /// Erreur d'un codec vidéo.
    pub fn codec(error: impl std::fmt::Display) -> Self {
        Self::Codec(error.to_string())
    }
}

//! Client screen-share chain (F117, F120–F123), without interface and
//! without system-specific code: capture and codecs go through the traits
//! of [`traits`](ScreenSource), implemented by `crates/platform` and by
//! test fakes.
//!
//! Outgoing share: source → NV12 images → preview, then, from "Share" on, a hub
//! ([`sender`]) → one H.264 encoding thread per version someone receives (bitrate and
//! pacing according to the ceiling and the bandwidth estimate) → `screen` session; share sound → stereo
//! Opus 128 kbit/s → same session. Watched videos: `screen` session →
//! images to decode (starting from a key frame) → one decoding thread each →
//! latest image, ready for the screen ([`LatestPicture`]); sound of the shares
//! → audio engine ([`crate::VoiceLink::share`]), each at its own volume.
//!
//! Available with the `share` feature (default); the MCP and the bot do
//! without it.

mod backend;
mod bgra;
mod camera;
mod display;
#[cfg(test)]
pub(crate) mod fake;
#[cfg(test)]
pub(crate) mod fake_backend;
#[cfg(test)]
pub(crate) mod fake_pickers;
mod frame;
mod mirror;
mod pacing;
mod screen;
mod sender;
pub(crate) mod share;
mod source_picture;
mod traits;
mod viewer;
pub(crate) mod views;

#[cfg(test)]
mod tests;

pub use backend::{
    PickDone, PickError, PickRequest, PickedShare, ScreenName, ShareSupport, SourceKey,
    SourceOption, SourcePicker, SourceTitle, UnavailableReason, VideoCodecs,
};
pub use camera::{
    CameraAccess, CameraError, CameraKey, CameraList, CameraOption, CameraPermission, CameraSink,
    CameraSource, CameraSystem, CamerasChanged,
};
pub(crate) use display::DisplayBuffers;
pub use display::{DisplayBuffer, LatestPicture, Picture, ViewDecoder};
pub use frame::{ColorRange, EncodedFrame, FrameKind, FrameSize, MAX_DIMENSION, VideoFrame};
pub(crate) use mirror::mirrored;
pub(crate) use pacing::split::Demand;
#[cfg(test)]
pub(crate) use pacing::split::VideoDemand;
pub use pacing::{Definition, EncoderTarget, ShareQuality, Smoothness};
pub use screen::{PausedVideos, ScreenShare};
#[cfg(test)]
pub(crate) use screen::{lose, offer as offer_tracks};
pub use sender::{Cameras, OpenCamera, PreparedShare, Retuned, SameSource, SendState, ShareInputs};
pub(crate) use sender::{SharedSound, SoundSwitch};
pub use source_picture::{SourceImage, SourcePicture, THUMBNAIL_BOX};
pub use traits::{
    CaptureRequest, Delivery, FrameSink, ScreenSource, ShareAudioSink, ShareAudioSource, SourceEnd,
    SourceEnding, VideoDecoder, VideoEncoder,
};
pub use views::VideoId;

use crate::audio::AudioError;
use crate::voice::VoiceError;

/// Last image of a source captured here (preview, own share); `None` before
/// the first.
pub type LatestFrame = tokio::sync::watch::Receiver<Option<std::sync::Arc<VideoFrame>>>;

/// Share chain error.
#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    /// Malformed image (dimensions, plane sizes).
    #[error("image invalide : {0}")]
    InvalidFrame(&'static str),
    /// Function unavailable on this system, or refused (permission).
    #[error("indisponible : {0}")]
    Unavailable(String),
    /// Camera that does not open, for a reason the user can act on (F449).
    #[error(transparent)]
    Camera(#[from] CameraError),
    /// Video encoder or decoder error.
    #[error("codec vidéo : {0}")]
    Codec(String),
    /// Share sound codec error.
    #[error(transparent)]
    Audio(#[from] AudioError),
    /// `screen` session error.
    #[error(transparent)]
    Transport(#[from] VoiceError),
    /// A share is already in progress in this session.
    #[error("un partage est déjà en cours")]
    AlreadySharing,
    /// The chain is stopped.
    #[error("chaîne de partage arrêtée")]
    Stopped,
}

impl MediaError {
    /// Error of a video codec.
    pub fn codec(error: impl std::fmt::Display) -> Self {
        Self::Codec(error.to_string())
    }
}

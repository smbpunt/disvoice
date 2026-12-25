//! System-specific screen sharing (F117, F121, F122, F129): picker,
//! image and sound capture, H.264 encoder and decoder. This module only
//! returns implementations of the traits of
//! [`disvoice_client_core::media`]; the pipeline itself (pacing, bitrate,
//! session) lives in `client-core`.
//!
//! One folder per system (`macos/`, `windows/`) and an "unavailable"
//! implementation for the others ([`unavailable`]), chosen by `#[cfg]`.
//! Watching a share (decoder) does not depend on [`support`]: it stays
//! possible where sharing is not.

// Its reading of the system images also serves the cameras.
#[cfg(target_os = "macos")]
pub(crate) mod macos;
// Also compiled in tests everywhere, to check that it does not panic.
#[cfg(any(test, not(any(target_os = "macos", windows))))]
mod unavailable;
// Also compiled in tests everywhere, so that its pure rules (no system
// call) are checked on any development machine. Its use of Media Foundation
// also serves the cameras.
#[cfg(any(windows, test))]
pub(crate) mod windows;

#[cfg(windows)]
use self::windows as imp;
#[cfg(target_os = "macos")]
use macos as imp;
#[cfg(not(any(target_os = "macos", windows)))]
use unavailable as imp;

#[cfg(any(test, target_os = "macos", windows))]
mod output_size;
mod system;

#[cfg(target_os = "macos")]
use std::any::Any;
use std::sync::Arc;

use disvoice_client_core::media::{
    DisplayBuffer, FrameSize, MediaError, PickError, VideoDecoder, VideoEncoder,
};
/// Availability of sharing (F129) and chosen source, under the
/// `client-core` contract.
pub use disvoice_client_core::media::{PickedShare, ShareSupport, UnavailableReason};
use disvoice_protocol::ShareSource;
pub use system::SystemShare;

/// Error of a sharing factory.
#[derive(Debug, thiserror::Error)]
pub enum ShareError {
    /// Function unavailable on this system.
    #[error("partage indisponible : {0}")]
    Unavailable(UnavailableReason),
    /// The user closed the picker without choosing anything.
    #[error("aucune source choisie")]
    Cancelled,
    /// The chosen source is gone (window closed, screen unplugged).
    #[error("the chosen source is gone")]
    Gone,
    /// The chosen window is minimised: nothing to capture.
    #[error("the chosen window is minimised")]
    Minimized,
    /// The system refused or failed (permission, picker, codec).
    #[error("{0}")]
    System(String),
}

impl From<ShareError> for PickError {
    fn from(error: ShareError) -> Self {
        match error {
            ShareError::Unavailable(reason) => PickError::Unavailable(reason),
            ShareError::Cancelled => PickError::Cancelled,
            ShareError::Gone => PickError::Gone,
            ShareError::Minimized => PickError::Minimized,
            ShareError::System(message) => PickError::Failed(message),
        }
    }
}

impl From<ShareError> for MediaError {
    fn from(error: ShareError) -> Self {
        match error {
            ShareError::System(message) => MediaError::Codec(message),
            other => MediaError::Unavailable(other.to_string()),
        }
    }
}

/// Picker callback, called once, from a system thread.
pub type PickDone = Box<dyn FnOnce(Result<PickedShare, ShareError>) + Send>;

/// Is sharing possible on this system? (F129)
pub fn support() -> ShareSupport {
    imp::support()
}

/// System version, the one the sharing rule reads, for "About"
/// (F147): "15.2.1" on macOS, "11 (26100)" on Windows; `None`
/// elsewhere or if the system does not give it.
pub fn system_version() -> Option<String> {
    imp::system_version()
}

/// Opens the system picker on the screens, on the windows, or on both
/// (`None`); returns immediately, `done` receives the choice, [`ShareError::Cancelled`] if
/// the user closes the picker, or [`ShareError::Unavailable`] if
/// [`support`] does not return [`ShareSupport::Available`]. It can be shown
/// again at any time, a share running or not (F448, F456); the request it
/// replaces is cancelled. Nothing is captured before the chosen source is
/// started. Always unavailable on Windows, whose list is drawn by the
/// client ([`SystemShare`]).
pub fn pick(kind: Option<ShareSource>, done: PickDone) {
    imp::pick(kind, done);
}

/// System H.264 encoder (Annex B, no B-frames, profile `42e01f`).
pub fn video_encoder() -> Result<Box<dyn VideoEncoder>, ShareError> {
    imp::video_encoder()
}

/// System H.264 decoder (Annex B → NV12). Does not depend on
/// [`support`]: watching works wherever the decoder exists.
pub fn video_decoder() -> Result<Box<dyn VideoDecoder>, ShareError> {
    imp::video_decoder()
}

/// `core-video` image buffer, the one `gpui::surface` draws.
#[cfg(target_os = "macos")]
pub use core_video::pixel_buffer::CVPixelBuffer;

/// Buffer that `gpui::surface` draws without conversion (macOS): full-range
/// NV12, backed by an IOSurface.
#[cfg(target_os = "macos")]
fn display_buffer(size: FrameSize) -> Result<Option<Arc<dyn DisplayBuffer>>, MediaError> {
    Ok(Some(Arc::new(macos::SurfaceBuffer::new(size)?)))
}

/// No such buffer: the client converts the pictures.
#[cfg(not(target_os = "macos"))]
fn display_buffer(_size: FrameSize) -> Result<Option<Arc<dyn DisplayBuffer>>, MediaError> {
    Ok(None)
}

/// What `gpui::surface` draws of a buffer made by [`SystemShare`]; `None` for
/// that of another.
#[cfg(target_os = "macos")]
pub fn video_surface(buffer: &dyn DisplayBuffer) -> Option<CVPixelBuffer> {
    let buffer: &dyn Any = buffer;
    let buffer = buffer.downcast_ref::<macos::SurfaceBuffer>()?;
    Some(buffer.pixels())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_unavailable_reason_reads_as_a_sentence() {
        let too_old = UnavailableReason::SystemTooOld {
            minimum: "macOS 14",
        };
        assert_eq!(too_old.to_string(), "il faut macOS 14 ou plus");
        assert_eq!(
            UnavailableReason::NotSupported.to_string(),
            "non pris en charge sur ce système"
        );
        let missing = UnavailableReason::MissingComponent {
            component: "Media Foundation",
        };
        assert_eq!(
            missing.to_string(),
            "composant du système manquant : Media Foundation"
        );
        assert_eq!(
            ShareError::Unavailable(missing).to_string(),
            "partage indisponible : composant du système manquant : Media Foundation"
        );
    }
}

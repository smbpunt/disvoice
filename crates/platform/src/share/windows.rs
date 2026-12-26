//! Screen sharing on Windows (F117, F121, F122):
//!
//! - **Picker**: list of screens and windows built here
//!   ([`sources`]) and drawn by the client, with a still picture of each
//!   ([`picture`]); [`open`] opens the chosen source, beside those already
//!   open. The system picker (`pick`) is not used: it does not say
//!   which window was chosen, hence which process to capture
//!   the sound from.
//! - **Image**: Windows.Graphics.Capture (cursor included), conversion to
//!   NV12 at the wanted size by the Direct3D 11 video processor, then
//!   read back into memory: the `client-core` traits pass in-memory
//!   frames (cost of the read-back not measured).
//! - **Sound**: per-process WASAPI loopback, "this process and its
//!   children" for a window, "everything except Disvoice" for a screen.
//!   Absent before build 20348 (Windows 10): the share starts without sound.
//! - **Codec**: Media Foundation H.264 encoder (hardware if there is
//!   one that accepts in-memory frames, software otherwise) and Media
//!   Foundation H.264 decoder, each in its own COM thread.
//!
//! The rules (version, list, size, sound format, pacing, H.264 stream)
//! are pure functions, compiled and tested on all systems;
//! the rest exists only on Windows.

// Outside Windows, only the pure rules are compiled (for their tests):
// the functions that call them do not exist.
#![cfg_attr(not(windows), allow(dead_code, unused_imports))]

mod audio_format;
#[cfg(test)]
mod codec_skip;
mod exchange;
mod h264;
mod keyframes;
mod nv12;
mod pacing;
mod patient;
mod picker;
mod presence;
mod rates;
mod sizing;
mod stable_size;
mod thumbnail;
pub(crate) mod ticks;
mod version;

#[cfg(windows)]
mod capture;
#[cfg(windows)]
pub(crate) mod com;
#[cfg(windows)]
pub(crate) mod decoder;
#[cfg(windows)]
mod encoder;
#[cfg(windows)]
mod gpu;
#[cfg(windows)]
pub(crate) mod mf;
#[cfg(windows)]
pub(crate) mod mfplat;
#[cfg(windows)]
mod share_audio;
#[cfg(all(test, windows))]
mod test_window;
#[cfg(all(test, windows))]
mod tests;

pub(crate) use patient::Patient;
#[cfg(windows)]
pub(crate) use platform::{
    open, pick, sources, support, system_version, video_decoder, video_encoder,
};
#[cfg(windows)]
pub(crate) use thumbnail::picture;

#[cfg(windows)]
mod platform {
    use disvoice_client_core::media::{SourceKey, SourceOption, VideoDecoder, VideoEncoder};
    use disvoice_protocol::ShareSource;

    use super::capture::WindowsScreen;
    use super::encoder::{EncoderChoice, MfEncoder};
    use super::picker::{self, Identity, Target};
    use super::share_audio::{Loopback, ProcessLoopback};
    use super::{capture, decoder, mfplat, version};
    use crate::share::{PickDone, PickedShare, ShareError, ShareSupport, UnavailableReason};

    /// Windows version, for "About" (F147).
    pub(crate) fn system_version() -> Option<String> {
        version::current_build().map(version::label)
    }

    /// Is sharing possible? Windows 10 1903 at least, and
    /// Windows.Graphics.Capture present (absent from some server
    /// editions).
    pub(crate) fn support() -> ShareSupport {
        if !version::capture_allowed(version::current_build()) {
            return ShareSupport::Unavailable(UnavailableReason::SystemTooOld {
                minimum: version::CAPTURE_MIN_LABEL,
            });
        }
        if !capture::is_supported() {
            return ShareSupport::Unavailable(UnavailableReason::NotSupported);
        }
        if !mfplat::is_present() {
            tracing::warn!("sharing unavailable: {}", mfplat::COMPONENT);
            return ShareSupport::Unavailable(UnavailableReason::MissingComponent {
                component: mfplat::COMPONENT,
            });
        }
        ShareSupport::Available
    }

    /// The system picker is not used on Windows (see the
    /// module): the client shows [`sources`] and calls [`open`].
    pub(crate) fn pick(_kind: Option<ShareSource>, done: PickDone) {
        done(Err(ShareError::Unavailable(
            UnavailableReason::NotSupported,
        )));
    }

    /// Shareable screens and windows, for the client's picker: the
    /// screens first (the main one first), then the foreground
    /// windows, without Disvoice's nor the minimised ones. Empty if the
    /// system returns nothing (session without a desktop); does not panic.
    pub(crate) fn sources() -> Vec<SourceOption> {
        picker::build_list(picker::monitors(), picker::windows(), std::process::id())
    }

    /// Opens the source chosen in [`sources`]: the image capture, and
    /// the sound capture if this Windows can isolate an application's sound
    /// (F122); otherwise `audio` is `None` and the share starts without sound. The
    /// capture only starts at the `start` of the returned sources.
    pub(crate) fn open(source: SourceKey) -> Result<PickedShare, ShareError> {
        if let ShareSupport::Unavailable(reason) = support() {
            return Err(ShareError::Unavailable(reason));
        }
        let (target, kind, loopback) = match picker::identity(source) {
            Identity::Screen => {
                let monitor =
                    picker::find_monitor(picker::monitors(), source).ok_or(ShareError::Gone)?;
                let target = Target::Monitor {
                    handle: monitor.handle,
                };
                let loopback = Loopback::ExcludeTree(std::process::id());
                (target, ShareSource::Screen, loopback)
            }
            Identity::Window { hwnd, pid } => {
                if !picker::window_exists(hwnd, pid) {
                    return Err(ShareError::Gone);
                }
                if picker::is_minimized(hwnd) {
                    return Err(ShareError::Minimized);
                }
                (
                    Target::Window { hwnd, pid },
                    ShareSource::Window,
                    Loopback::IncludeTree(pid),
                )
            }
        };
        let audio = version::app_audio_allowed(version::current_build())
            .then(|| Box::new(ProcessLoopback::new(loopback)) as _);
        if audio.is_none() {
            tracing::info!("per-process audio loopback absent: sharing without sound");
        }
        Ok(PickedShare {
            video: Box::new(WindowsScreen::new(target, kind)),
            audio,
        })
    }

    /// Media Foundation H.264 encoder, hardware first.
    pub(crate) fn video_encoder() -> Result<Box<dyn VideoEncoder>, ShareError> {
        MfEncoder::new(EncoderChoice::HardwareFirst)
            .map(|encoder| Box::new(encoder) as _)
            .map_err(|error| ShareError::System(error.to_string()))
    }

    /// Media Foundation H.264 decoder.
    pub(crate) fn video_decoder() -> Result<Box<dyn VideoDecoder>, ShareError> {
        decoder::MfDecoder::new()
            .map(|decoder| Box::new(decoder) as _)
            .map_err(|error| ShareError::System(error.to_string()))
    }
}

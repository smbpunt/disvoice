//! Screen sharing on macOS: system picker
//! (`SCContentSharingPicker`), image and sound capture through
//! ScreenCaptureKit, H.264 encoder and decoder through VideoToolbox.
//!
//! The rules and conversions (minimum version, Annex B ↔ AVCC, NV12 planes,
//! stereo sound) are pure functions (`version`, `h264`, `nv12`,
//! `stereo`), tested without a screen or permission; the rest is a thin
//! layer of system calls. Encoder and decoder are tested together on
//! generated images (`tests`).

mod capture;
mod cf;
mod decoder;
mod encoded;
mod encoder;
mod exclusive;
mod h264;
mod nv12;
mod picker;
mod pixels;
mod share_audio;
mod stereo;
mod surface;
mod version;

pub(crate) use surface::{fill, pixel_buffer};
pub use encoder::{Output, Tuning, VtEncoder};

#[cfg(test)]
mod tests;

use disvoice_client_core::media::{VideoDecoder, VideoEncoder};

use super::{PickDone, ShareError, ShareSupport};

pub(crate) fn support() -> ShareSupport {
    version::support_for(version::current())
}

pub(crate) fn system_version() -> Option<String> {
    version::current_text()
}

pub(crate) fn pick(done: PickDone) {
    match support() {
        ShareSupport::Available => picker::show(done),
        ShareSupport::Unavailable(reason) => done(Err(ShareError::Unavailable(reason))),
    }
}

pub(crate) fn pick_kind(kind: disvoice_protocol::ShareSource, own_bundle: &str, done: PickDone) {
    picker::show_kind(kind, own_bundle, done);
}

pub(crate) fn video_encoder() -> Result<Box<dyn VideoEncoder>, ShareError> {
    Ok(Box::new(encoder::VtEncoder::new()))
}

pub(crate) fn video_decoder() -> Result<Box<dyn VideoDecoder>, ShareError> {
    Ok(Box::new(decoder::VtDecoder::new()))
}

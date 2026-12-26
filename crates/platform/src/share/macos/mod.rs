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
pub(crate) mod cf;
mod decoder;
mod encoded;
mod encoder;
mod ending;
mod exclusive;
mod h264;
pub(crate) mod nv12;
mod picker;
pub(crate) mod pixels;
mod share_audio;
mod stereo;
mod surface;
mod version;

pub(crate) use surface::SurfaceBuffer;

#[cfg(test)]
mod tests;

use disvoice_client_core::media::{VideoDecoder, VideoEncoder};

use disvoice_protocol::ShareSource;

use super::{PickDone, ShareError, ShareSupport};

pub(crate) fn support() -> ShareSupport {
    version::support_for(version::current())
}

pub(crate) fn system_version() -> Option<String> {
    version::current_text()
}

pub(crate) fn pick(kind: Option<ShareSource>, done: PickDone) {
    match support() {
        ShareSupport::Available => picker::show(kind, done),
        ShareSupport::Unavailable(reason) => done(Err(ShareError::Unavailable(reason))),
    }
}

pub(crate) fn video_encoder() -> Result<Box<dyn VideoEncoder>, ShareError> {
    Ok(Box::new(encoder::VtEncoder::new()))
}

pub(crate) fn video_decoder() -> Result<Box<dyn VideoDecoder>, ShareError> {
    Ok(Box::new(decoder::VtDecoder::new()))
}

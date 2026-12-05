//! Partage d'écran sous macOS : sélecteur du système
//! (`SCContentSharingPicker`), capture de l'image et du son par
//! ScreenCaptureKit, encodeur et décodeur H.264 par VideoToolbox.
//!
//! Les règles et conversions (version minimale, Annex B ↔ AVCC, plans NV12,
//! son stéréo) sont des fonctions pures (`version`, `h264`, `nv12`,
//! `stereo`), testées sans écran ni autorisation ; le reste est une couche
//! fine d'appels au système. Encodeur et décodeur sont testés ensemble sur
//! des images générées (`tests`).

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

pub(crate) use surface::pixel_buffer;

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

pub(crate) fn video_encoder() -> Result<Box<dyn VideoEncoder>, ShareError> {
    Ok(Box::new(encoder::VtEncoder::new()))
}

pub(crate) fn video_decoder() -> Result<Box<dyn VideoDecoder>, ShareError> {
    Ok(Box::new(decoder::VtDecoder::new()))
}

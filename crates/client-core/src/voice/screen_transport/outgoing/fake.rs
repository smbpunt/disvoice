//! Fake `screen` session, for the tests of the encoding threads: it keeps
//! what they hand over, in order, and says what the real one would.

use std::sync::Arc;

use disvoice_protocol::{VideoKind, VideoVersion, WantedVersions};
use tokio::sync::mpsc;

use super::{Content, Media, MediaOutlet, SenderSignals};
use crate::media::EncodedFrame;
use crate::voice::OutgoingFrame;
use crate::voice::screen_transport::Bell;

/// What an encoding thread handed over.
pub(crate) enum Handed {
    /// Encoded frame of a version.
    Picture(VideoVersion, EncodedFrame),
    /// Frame of the sound.
    Sound(OutgoingFrame),
}

/// Fake session of a share.
pub(crate) struct FakeSession {
    signals: Arc<SenderSignals>,
    outlet: MediaOutlet,
    media: mpsc::Receiver<Media>,
}

impl FakeSession {
    /// Established session, its tracks negotiated, with room for `capacity`
    /// frames.
    pub(crate) fn new(bell: &Arc<Bell>, capacity: usize) -> Self {
        let none = WantedVersions::default();
        let signals = SenderSignals::new(VideoKind::Share, &none, Arc::clone(bell));
        for version in [VideoVersion::Full, VideoVersion::Light] {
            signals.version(version).set_ready(true);
        }
        let signals = Arc::new(signals);
        let (sender, media) = mpsc::channel(capacity);
        Self {
            outlet: MediaOutlet::new(sender, Arc::clone(&signals)),
            signals,
            media,
        }
    }

    pub(crate) fn outlet(&self) -> MediaOutlet {
        self.outlet.clone()
    }

    /// The server asks for a key frame of this version.
    pub(crate) fn ask_keyframe(&self, version: VideoVersion) {
        self.signals.version(version).ask_keyframe();
    }

    /// The link is estimated at `kbps`.
    pub(crate) fn estimate(&self, kbps: u32) {
        self.signals.set_estimate_kbps(kbps);
    }

    /// Next thing handed over, if there is one already.
    pub(crate) fn next(&mut self) -> Option<Handed> {
        Some(match self.media.try_recv().ok()?.content {
            Content::Picture(version, frame) => Handed::Picture(version, frame),
            Content::Sound(frame) => Handed::Sound(frame),
        })
    }
}

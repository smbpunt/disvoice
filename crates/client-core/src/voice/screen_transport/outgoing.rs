//! What goes from the encoding threads to the session, and what the session
//! tells them back, version by version. Neither side ever waits for the
//! other: the media goes through a bounded queue, the signals are atomics, and
//! a [`Bell`] says that one of them changed.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use disvoice_protocol::{VideoKind, VideoVersion, WantedVersions};
use tokio::sync::mpsc;

use super::Bell;
use crate::media::EncodedFrame;
use crate::voice::OutgoingFrame;

/// Room of a version while the link has no estimate.
const NO_ESTIMATE: u32 = u32::MAX;

/// Signals of one version, read lock-free.
#[derive(Debug)]
pub(crate) struct VersionSignals {
    /// Session established and track negotiated: before that, a frame would
    /// be lost.
    ready: AtomicBool,
    /// Someone receives this version (F468).
    wanted: AtomicBool,
    /// A key frame is asked for; reset by the encoding thread.
    keyframe: AtomicBool,
    /// What the link leaves to this version, in kbit/s; [`NO_ESTIMATE`] as
    /// long as nothing is known of it.
    room_kbps: AtomicU32,
    /// Rung at each change that gives something to encode.
    bell: Arc<Bell>,
}

impl VersionSignals {
    fn new(bell: Arc<Bell>) -> Self {
        Self {
            ready: AtomicBool::new(false),
            wanted: AtomicBool::new(false),
            keyframe: AtomicBool::new(false),
            room_kbps: AtomicU32::new(NO_ESTIMATE),
            bell,
        }
    }

    /// Is a frame of this version to be encoded now?
    pub(crate) fn is_open(&self) -> bool {
        self.is_wanted() && self.ready.load(Ordering::Relaxed)
    }

    /// Does someone receive this version?
    pub(crate) fn is_wanted(&self) -> bool {
        self.wanted.load(Ordering::Acquire)
    }

    /// Is a key frame asked for? Asked once.
    pub(crate) fn take_keyframe(&self) -> bool {
        self.keyframe.swap(false, Ordering::Relaxed)
    }

    /// Bitrate the link leaves to this version, in kbit/s, if it has an
    /// estimate.
    pub(crate) fn room_kbps(&self) -> Option<u32> {
        Some(self.room_kbps.load(Ordering::Relaxed)).filter(|kbps| *kbps != NO_ESTIMATE)
    }

    pub(super) fn set_room_kbps(&self, kbps: u32) {
        self.room_kbps
            .store(kbps.min(NO_ESTIMATE - 1), Ordering::Relaxed);
    }

    /// The rest would not decode, or a viewer waits: a key frame is due.
    pub(super) fn ask_keyframe(&self) {
        self.keyframe.store(true, Ordering::Relaxed);
        self.bell.ring();
    }

    pub(super) fn set_ready(&self, ready: bool) {
        if self.ready.swap(ready, Ordering::Relaxed) != ready {
            self.bell.ring();
        }
    }

    /// Wanted again, the stream starts from a key frame.
    fn set_wanted(&self, wanted: bool) {
        if wanted == self.is_wanted() {
            return;
        }
        if wanted {
            self.keyframe.store(true, Ordering::Relaxed);
        }
        self.wanted.store(wanted, Ordering::Release);
        self.bell.ring();
    }
}

/// What the session tells the encoding threads of one outgoing video.
#[derive(Debug)]
pub(crate) struct SenderSignals {
    kind: VideoKind,
    full: VersionSignals,
    light: VersionSignals,
}

impl SenderSignals {
    /// Signals of a video of which these versions are wanted; `bell` wakes its
    /// encoding threads.
    pub(crate) fn new(kind: VideoKind, wanted: &WantedVersions, bell: Arc<Bell>) -> Self {
        let signals = Self {
            kind,
            full: VersionSignals::new(Arc::clone(&bell)),
            light: VersionSignals::new(bell),
        };
        signals.want(wanted);
        signals
    }

    /// Share or webcam.
    pub(crate) fn kind(&self) -> VideoKind {
        self.kind
    }

    /// Signals of this version.
    pub(crate) fn version(&self, version: VideoVersion) -> &VersionSignals {
        match version {
            VideoVersion::Full => &self.full,
            VideoVersion::Light => &self.light,
        }
    }

    /// The server's last list, followed at once: what is no longer wanted
    /// stops here, frames already queued included.
    pub(crate) fn want(&self, wanted: &WantedVersions) {
        for version in [VideoVersion::Full, VideoVersion::Light] {
            self.version(version)
                .set_wanted(wanted.as_slice().contains(&version));
        }
    }

    /// Does someone receive this video? Its sound goes with any version.
    pub(crate) fn is_watched(&self) -> bool {
        self.full.is_wanted() || self.light.is_wanted()
    }
}

/// What an encoding thread produced.
pub(super) enum Content {
    /// Encoded frame of a version.
    Picture(VideoVersion, EncodedFrame),
    /// Stereo Opus frame.
    Sound(OutgoingFrame),
}

/// Media waiting to be sent, and the outgoing video it comes from: what a
/// stopped one left in the queue does not go out under the next.
pub(super) struct Media {
    pub(super) from: Arc<SenderSignals>,
    pub(super) content: Content,
}

/// Way of the encoding threads to the session, usable from any thread and
/// without waiting: media that finds no room is lost, like a late packet.
#[derive(Debug, Clone)]
pub(crate) struct MediaOutlet {
    media: mpsc::Sender<Media>,
    signals: Arc<SenderSignals>,
}

impl MediaOutlet {
    pub(super) fn new(media: mpsc::Sender<Media>, signals: Arc<SenderSignals>) -> Self {
        Self { media, signals }
    }

    /// What the session says of this outgoing video.
    pub(crate) fn signals(&self) -> &Arc<SenderSignals> {
        &self.signals
    }

    /// Encoded frame of a version; `false` if it is lost.
    pub(crate) fn picture(&self, version: VideoVersion, frame: EncodedFrame) -> bool {
        self.push(Content::Picture(version, frame))
    }

    /// Frame of the sound; `false` if it is lost.
    pub(crate) fn sound(&self, frame: OutgoingFrame) -> bool {
        self.push(Content::Sound(frame))
    }

    fn push(&self, content: Content) -> bool {
        let from = Arc::clone(&self.signals);
        self.media.try_send(Media { from, content }).is_ok()
    }
}

#[cfg(test)]
pub(crate) mod fake;

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted(versions: &[VideoVersion]) -> WantedVersions {
        WantedVersions::new(versions.to_vec()).unwrap()
    }

    /// F468: nothing to send before the first list, then each version follows
    /// the last list at once and starts again from a key frame.
    #[test]
    fn each_version_follows_the_list_of_the_server() {
        let bell = Arc::new(Bell::default());
        let none = WantedVersions::default();
        let signals = SenderSignals::new(VideoKind::Share, &none, Arc::clone(&bell));
        let [full, light] =
            [VideoVersion::Full, VideoVersion::Light].map(|version| signals.version(version));
        full.set_ready(true);
        light.set_ready(true);
        assert!(!full.is_open() && !light.is_open() && !signals.is_watched());

        let quiet = bell.rings();
        signals.want(&wanted(&[VideoVersion::Light]));
        assert!(bell.rings() > quiet, "the encoding thread is woken");
        assert!(!full.is_open() && light.is_open() && signals.is_watched());
        assert!(light.take_keyframe() && !light.take_keyframe());
        assert!(!full.take_keyframe(), "the versions have their own signals");

        signals.want(&wanted(&[VideoVersion::Light, VideoVersion::Full]));
        assert!(full.is_open() && full.take_keyframe());
        assert!(!light.take_keyframe(), "already flowing");
        light.set_ready(false);
        assert!(!light.is_open() && light.is_wanted());

        signals.want(&WantedVersions::default());
        assert!(!full.is_open() && !signals.is_watched());
    }
}

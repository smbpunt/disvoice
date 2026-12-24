//! Thread of the outgoing share picture: captured image → pacing
//! ([`FrameGate`]) → encoder set by [`Pacing`] → session. A key frame is
//! forced when the version starts to go out (session established, someone
//! receives it), on the server's request, and after any encoded image that
//! did not go out (the rest would not decode).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use disvoice_protocol::{VideoBitrate, VideoVersion};

use crate::media::pacing::{EncoderTarget, FrameGate, KeyframeVerdict, Pacing};
use crate::media::share::{FramePlan, OutgoingShare};
use crate::media::traits::{FrameQueue, VideoEncoder};
use crate::media::{EncodedFrame, FrameKind, VideoFrame};
use crate::voice::screen_transport::MediaOutlet;

/// Maximum wait for an image before rechecking the stop.
pub(super) const FRAME_WAIT: Duration = Duration::from_millis(100);

/// Version encoded: the light one is not yet.
pub(super) const VERSION: VideoVersion = VideoVersion::Full;

/// Video thread: capture → encoder → session.
pub(super) struct VideoWorker {
    frames: FrameQueue,
    encoder: Box<dyn VideoEncoder>,
    links: VideoLinks,
    pacing: Pacing,
    share: OutgoingShare,
    gate: FrameGate,
    target: Option<EncoderTarget>,
}

/// What ties the thread to the session and to the rest of the share.
pub(super) struct VideoLinks {
    pub(super) outlet: MediaOutlet,
    /// Server's ceiling, in kbit/s.
    pub(super) cap_kbps: Arc<AtomicU32>,
    pub(super) stop: Arc<AtomicBool>,
    /// Key frames too big for the ceiling, even at the lowest.
    pub(super) blocked: Arc<AtomicBool>,
}

impl VideoWorker {
    pub(super) fn new(
        frames: FrameQueue,
        encoder: Box<dyn VideoEncoder>,
        links: VideoLinks,
        pacing: Pacing,
    ) -> Self {
        Self {
            frames,
            encoder,
            links,
            pacing,
            share: OutgoingShare::default(),
            gate: FrameGate::default(),
            target: None,
        }
    }

    pub(super) fn run(mut self) {
        while !self.links.stop.load(Ordering::Relaxed) && !self.links.outlet.is_closed() {
            match self.frames.frames.recv_timeout(FRAME_WAIT) {
                Ok(frame) => self.process(&frame),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        let dropped = self.frames.dropped.load(Ordering::Relaxed);
        tracing::debug!("share stopped; {dropped} images lost before the encoder");
    }

    /// Reads the session signals and the ceiling.
    fn refresh(&mut self) {
        let signals = self.links.outlet.signals();
        let version = signals.version(VERSION);
        self.share.set_open(version.is_open());
        if version.take_keyframe() {
            self.share.keyframe_requested();
        }
        if let Some(estimate) = signals.estimate_kbps() {
            self.pacing.set_estimate(estimate);
        }
        if let Ok(cap) = VideoBitrate::from_kbps(self.links.cap_kbps.load(Ordering::Relaxed)) {
            self.pacing.set_cap(cap);
        }
    }

    /// Sets the encoder for the images to come.
    fn set_target(&mut self, now: Instant) -> EncoderTarget {
        let target = self.pacing.target(now);
        if self.target != Some(target) {
            match self.encoder.set_target(target) {
                Ok(()) => self.target = Some(target),
                Err(error) => tracing::warn!("encoder setting: {error}"),
            }
        }
        target
    }

    fn process(&mut self, frame: &VideoFrame) {
        let now = Instant::now();
        self.refresh();
        let FramePlan::Encode { keyframe } = self.share.plan() else {
            return;
        };
        let target = self.set_target(now);
        if !self.gate.admit(frame.timestamp(), target.frame_rate) && !keyframe {
            return;
        }
        let wanted = if keyframe {
            FrameKind::Key
        } else {
            FrameKind::Delta
        };
        match self.encoder.encode(frame, wanted) {
            Ok(Some(encoded)) => self.send(encoded, now),
            Ok(None) => {}
            Err(error) => {
                tracing::warn!("encoding an image: {error}");
                self.share.keyframe_lost();
            }
        }
    }

    fn send(&mut self, encoded: EncodedFrame, now: Instant) {
        let keyframe = encoded.is_keyframe();
        if keyframe && !self.admit_keyframe(encoded.data().len(), now) {
            self.share.keyframe_lost();
            return;
        }
        if self.links.outlet.picture(VERSION, encoded) {
            self.share.sent(keyframe);
        } else {
            // The rest would not decode without this image.
            self.share.keyframe_lost();
        }
    }

    /// Can a key frame of `bytes` bytes go out? Otherwise the bitrate
    /// drops, and at the lowest the share state says so.
    fn admit_keyframe(&mut self, bytes: usize, now: Instant) -> bool {
        let verdict = self.pacing.judge_keyframe(bytes, now);
        let unsendable = verdict == KeyframeVerdict::Unsendable;
        let was_blocked = self.links.blocked.swap(unsendable, Ordering::Relaxed);
        // Signalled once, on switching to the blocked state.
        if unsendable && !was_blocked {
            tracing::warn!("key frame of {bytes} bytes: the share does not fit under the ceiling");
        }
        match verdict {
            KeyframeVerdict::Send | KeyframeVerdict::SendAndSlowDown => true,
            KeyframeVerdict::Drop | KeyframeVerdict::Unsendable => {
                tracing::debug!("key frame of {bytes} bytes, too big for the ceiling: redone");
                false
            }
        }
    }
}

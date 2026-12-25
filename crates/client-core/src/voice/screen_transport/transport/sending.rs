//! Sending side of the `screen` session: frames of the outgoing share and of
//! the webcam on the track of their version, what the encoding threads are told
//! of it, and the upstream bitrate asked of str0m ([`Uplink`]), then shared
//! out between them ([`Demand`]).
//!
//! [`Uplink`]: super::Uplink

use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{TrackRole, VideoKind, VideoVersion};
use str0m::Input;
use str0m::bwe::Bitrate;
use str0m::media::{Frequency, MediaTime, Mid};

use super::{Transport, VIDEO_CLOCK};
use crate::media::{Demand, EncodedFrame};
use crate::voice::screen_transport::outgoing::{Content, Media, SenderSignals};
use crate::voice::screen_transport::tracks::{picture_role, sound_role};
use crate::voice::{OutgoingFrame, SAMPLES_PER_FRAME};

const VERSIONS: [VideoVersion; 2] = [VideoVersion::Full, VideoVersion::Light];

/// Outgoing videos: a share and a webcam at most (F457).
#[derive(Debug, Default)]
pub(super) struct Senders {
    share: Option<Arc<SenderSignals>>,
    webcam: Option<Arc<SenderSignals>>,
}

impl Senders {
    fn of(&mut self, kind: VideoKind) -> &mut Option<Arc<SenderSignals>> {
        match kind {
            VideoKind::Share => &mut self.share,
            VideoKind::Webcam => &mut self.webcam,
        }
    }

    fn iter(&self) -> impl Iterator<Item = &Arc<SenderSignals>> {
        self.share.iter().chain(&self.webcam)
    }
}

impl Transport {
    /// Another outgoing video of this kind, or none: the media left by the
    /// previous one is no longer sent. What is already known of the link is
    /// passed on.
    pub(super) fn plug_sender(&mut self, kind: VideoKind, signals: Option<Arc<SenderSignals>>) {
        *self.senders.of(kind) = signals;
        self.publish_rooms();
        self.publish_sender_state();
    }

    /// Sends a frame of an outgoing video, if it is still the current one
    /// and someone still receives it (F468).
    pub(super) fn send(&mut self, Media { from, content }: Media) {
        let current = self.senders.of(from.kind()).as_ref();
        if !current.is_some_and(|current| Arc::ptr_eq(current, &from)) {
            return;
        }
        match content {
            Content::Picture(version, frame) => {
                let signals = from.version(version);
                let role = picture_role(from.kind(), version);
                // A frame lost here makes a key frame due: the rest would
                // not decode without it.
                if !signals.is_wanted() || !self.write_picture(role, frame) {
                    signals.ask_keyframe();
                }
            }
            Content::Sound(frame) => {
                if let Some(role) = sound_role(from.kind())
                    && from.is_watched()
                {
                    self.write_sound(role, frame);
                }
            }
        }
    }

    /// Sends a picture, timestamped at 90 kHz; `false` if it is lost.
    fn write_picture(&mut self, role: TrackRole, frame: EncodedFrame) -> bool {
        let ticks = frame.timestamp().as_micros() as u64 * VIDEO_CLOCK / 1_000_000;
        let time = MediaTime::new(ticks, Frequency::NINETY_KHZ);
        self.write(role, time, frame.into_data())
    }

    fn write_sound(&mut self, role: TrackRole, frame: OutgoingFrame) {
        let time = MediaTime::new(
            frame.sequence.wrapping_mul(SAMPLES_PER_FRAME),
            Frequency::FORTY_EIGHT_KHZ,
        );
        self.write(role, time, frame.payload);
    }

    /// Writes to a negotiated outgoing track; `false` if the media is lost
    /// (track not negotiated yet, session not established), as live media
    /// would be.
    fn write(&mut self, role: TrackRole, time: MediaTime, payload: Vec<u8>) -> bool {
        let mid = self.negotiation.lines().mid(role);
        let Some(writer) = mid.and_then(|mid| self.rtc.writer(mid)) else {
            return false;
        };
        let Some(pt) = writer.payload_params().next().map(|params| params.pt()) else {
            return false;
        };
        match writer.write(pt, Instant::now(), time, payload) {
            Ok(()) => true,
            Err(error) => {
                tracing::debug!("media not sent (screen): {error}");
                false
            }
        }
    }

    /// The server asks for a key frame on this track: only the version it
    /// carries makes one.
    pub(super) fn keyframe_asked(&self, mid: Mid) {
        let role = self.negotiation.lines().role(mid);
        for signals in self.senders.iter() {
            for version in VERSIONS {
                if role == Some(picture_role(signals.kind(), version)) {
                    signals.version(version).ask_keyframe();
                }
            }
        }
    }

    /// Tells the encoding threads which versions can go out: on an
    /// established session and a negotiated track only, str0m would silently
    /// lose the frame otherwise.
    pub(super) fn publish_sender_state(&self) {
        let connected = *self.connected.borrow();
        for signals in self.senders.iter() {
            for version in VERSIONS {
                let role = picture_role(signals.kind(), version);
                let negotiated = self.negotiation.lines().mid(role).is_some();
                signals.version(version).set_ready(connected && negotiated);
            }
        }
    }

    /// Shares out the link, once something is known of it.
    fn publish_rooms(&self) {
        let Some(estimate) = self.uplink.estimate() else {
            return;
        };
        for signals in self.senders.iter() {
            for version in VERSIONS {
                let room = self.demand.room(signals.kind(), version, estimate);
                signals.version(version).set_room_kbps(room);
            }
        }
    }

    /// New estimate of the upstream bandwidth.
    pub(super) fn estimated(&mut self, estimate: Bitrate) {
        let kbps = (estimate.as_u64() / 1000).clamp(1, u64::from(u32::MAX)) as u32;
        self.uplink.estimated(kbps);
        self.publish_rooms();
    }

    /// What one would like to send from now on.
    pub(super) fn desire(&mut self, demand: Demand, now: Instant) {
        self.demand = demand;
        self.publish_rooms();
        let kbps = demand.desired_kbps();
        if self.uplink.desire(kbps, now) {
            self.set_bitrate(kbps);
        }
    }

    /// Looks for a better link, if it is short of what is desired: the
    /// desired bitrate goes down for one turn, then back up, which makes
    /// str0m probe.
    pub(super) fn probe_if_due(&mut self, now: Instant) {
        let Some(low) = self.uplink.probe(now) else {
            return;
        };
        self.set_bitrate(low);
        self.handle(Input::Timeout(now));
        self.poll();
        self.set_bitrate(self.uplink.desired());
        self.handle(Input::Timeout(now));
    }

    /// No minimum: str0m would reach it with padding.
    fn set_bitrate(&mut self, desired_kbps: u32) {
        let desired = Bitrate::kbps(u64::from(desired_kbps));
        self.rtc.bwe().set_bitrate(Bitrate::ZERO, desired);
    }
}

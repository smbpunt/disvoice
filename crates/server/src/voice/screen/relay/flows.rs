//! State of the relayed videos: the requests and the limits of each of their
//! versions, and the tracks that can carry them.

use std::collections::HashMap;
use std::time::Instant;

use disvoice_protocol::{ShareAudio, TrackRole, UserId, VideoKind, VideoLimits, VideoVersion};

use super::super::keyframe::KeyframeLimiter;
use super::super::limits::{Gate, Rules};
use super::super::weight::{Meter, Weight, usual_kbps};

/// A version of a video.
#[derive(Debug)]
pub(super) struct Flow {
    pub(super) keyframes: KeyframeLimiter,
    pub(super) gate: Gate,
    /// Bitrate of its sender.
    pub(super) meter: Meter,
}

impl Flow {
    fn new(rules: Rules, now: Instant) -> Self {
        Self {
            keyframes: KeyframeLimiter::default(),
            gate: Gate::new(rules, now),
            meter: Meter::default(),
        }
    }
}

/// A relayed video.
#[derive(Debug)]
pub(super) struct Video {
    /// Viewers, in the order of their arrival, paused ones included.
    pub(super) viewers: Vec<UserId>,
    /// Rank among the videos in the order in which they were turned on.
    pub(super) rank: u64,
    /// The share was announced with its sound (F122). A webcam has none.
    pub(super) audio: ShareAudio,
    full: Flow,
    light: Flow,
}

impl Video {
    /// A video without viewer, within the limits of its kind.
    pub(super) fn new(
        kind: VideoKind,
        audio: ShareAudio,
        rank: u64,
        limits: &VideoLimits,
        now: Instant,
    ) -> Self {
        let flow = |version| Flow::new(Rules::of(limits, kind, version), now);
        Self {
            viewers: Vec::new(),
            rank,
            audio,
            full: flow(VideoVersion::Full),
            light: flow(VideoVersion::Light),
        }
    }

    /// New limits of its kind, applied live to each version.
    pub(super) fn set_limits(&mut self, kind: VideoKind, limits: &VideoLimits, now: Instant) {
        for version in [VideoVersion::Full, VideoVersion::Light] {
            let rules = Rules::of(limits, kind, version);
            self.flow_mut(version).gate.set_rules(rules, now);
        }
    }

    pub(super) fn flow_mut(&mut self, version: VideoVersion) -> &mut Flow {
        match version {
            VideoVersion::Full => &mut self.full,
            VideoVersion::Light => &mut self.light,
        }
    }

    /// What a version of this video, of this kind, weighs on a link (F487):
    /// never more than what the limits let through.
    pub(super) fn weight(&self, kind: VideoKind, version: VideoVersion) -> Weight {
        let flow = match version {
            VideoVersion::Full => &self.full,
            VideoVersion::Light => &self.light,
        };
        let cap = flow.gate.kbps();
        Weight {
            measured: flow.meter.kbps().map(|kbps| kbps.min(cap)),
            usual: usual_kbps(kind, version).min(cap),
        }
    }

    /// What was measured of the versions that are not sent any more counts less
    /// and less.
    pub(super) fn fade_weights(&mut self, kind: VideoKind, now: Instant) {
        let versions = [VideoVersion::Full, VideoVersion::Light];
        for version in versions {
            let usual = usual_kbps(kind, version);
            self.flow_mut(version).meter.fade(usual, now);
        }
    }

    /// What was measured no longer holds.
    pub(super) fn forget_weights(&mut self) {
        self.full.meter = Meter::default();
        self.light.meter = Meter::default();
    }

    pub(super) fn flows(&self) -> [(VideoVersion, &Flow); 2] {
        [
            (VideoVersion::Full, &self.full),
            (VideoVersion::Light, &self.light),
        ]
    }
}

/// Usable tracks of the sessions: connected, with these roles negotiated.
#[derive(Debug, Default)]
pub(super) struct Tracks {
    roles: HashMap<UserId, Vec<TrackRole>>,
}

impl Tracks {
    /// Replaces the tracks of `user`; returns the previous ones.
    pub(super) fn replace(&mut self, user: UserId, roles: Vec<TrackRole>) -> Vec<TrackRole> {
        let before = if roles.is_empty() {
            self.roles.remove(&user)
        } else {
            self.roles.insert(user, roles)
        };
        before.unwrap_or_default()
    }

    pub(super) fn has(&self, user: UserId, role: TrackRole) -> bool {
        self.roles
            .get(&user)
            .is_some_and(|roles| roles.contains(&role))
    }
}

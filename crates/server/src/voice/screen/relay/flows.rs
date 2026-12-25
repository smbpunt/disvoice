//! State of the relayed videos: the requests and the limits of each of their
//! versions, and the tracks that can carry them.

use std::collections::HashMap;
use std::time::Instant;

use disvoice_protocol::{ShareAudio, TrackRole, UserId, VideoLimits, VideoVersion};

use super::super::keyframe::KeyframeLimiter;
use super::super::limits::{Gate, Rules};

/// A version of a video.
#[derive(Debug)]
pub(super) struct Flow {
    pub(super) keyframes: KeyframeLimiter,
    pub(super) gate: Gate,
}

impl Flow {
    fn new(rules: Rules, now: Instant) -> Self {
        Self {
            keyframes: KeyframeLimiter::default(),
            gate: Gate::new(rules, now),
        }
    }
}

/// A relayed video.
#[derive(Debug)]
pub(super) struct Video {
    /// Viewers, in the order of their arrival, paused ones included.
    pub(super) viewers: Vec<UserId>,
    /// The share was announced with its sound (F122).
    pub(super) audio: ShareAudio,
    full: Flow,
    light: Flow,
}

impl Video {
    /// A share without viewer, within these limits.
    pub(super) fn share(audio: ShareAudio, limits: &VideoLimits, now: Instant) -> Self {
        let flow = |version| Flow::new(Rules::share(limits, version), now);
        Self {
            viewers: Vec::new(),
            audio,
            full: flow(VideoVersion::Full),
            light: flow(VideoVersion::Light),
        }
    }

    /// New limits, applied live to each version.
    pub(super) fn set_limits(&mut self, limits: &VideoLimits, now: Instant) {
        for version in [VideoVersion::Full, VideoVersion::Light] {
            let rules = Rules::share(limits, version);
            self.flow_mut(version).gate.set_rules(rules, now);
        }
    }

    pub(super) fn flow_mut(&mut self, version: VideoVersion) -> &mut Flow {
        match version {
            VideoVersion::Full => &mut self.full,
            VideoVersion::Light => &mut self.light,
        }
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

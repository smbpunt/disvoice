//! State of the relayed videos: the requests and the budget of each of their
//! versions, and the tracks that can carry them.

use std::collections::HashMap;
use std::time::Instant;

use disvoice_protocol::{
    LIGHT_SHARE_MAX_KBPS, ShareAudio, TrackRole, UserId, VideoBitrate, VideoVersion,
};

use super::super::budget::ShareBudget;
use super::super::keyframe::KeyframeLimiter;

/// A version of a video.
#[derive(Debug)]
pub(super) struct Flow {
    pub(super) keyframes: KeyframeLimiter,
    pub(super) budget: ShareBudget,
}

impl Flow {
    fn new(kbps: u32, now: Instant) -> Self {
        Self {
            keyframes: KeyframeLimiter::default(),
            budget: ShareBudget::new(kbps, now),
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
    /// A share without viewer, its full version capped at `cap`.
    pub(super) fn share(audio: ShareAudio, cap: VideoBitrate, now: Instant) -> Self {
        Self {
            viewers: Vec::new(),
            audio,
            full: Flow::new(cap.kbps(), now),
            light: Flow::new(light_kbps(cap), now),
        }
    }

    /// New cap: each version starts again with a full second in advance.
    pub(super) fn set_cap(&mut self, cap: VideoBitrate, now: Instant) {
        self.full.budget = ShareBudget::new(cap.kbps(), now);
        self.light.budget = ShareBudget::new(light_kbps(cap), now);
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

/// Cap of the light version of a share, in kbit/s: its own, or that of the
/// admin if it is lower.
fn light_kbps(cap: VideoBitrate) -> u32 {
    cap.kbps().min(LIGHT_SHARE_MAX_KBPS)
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

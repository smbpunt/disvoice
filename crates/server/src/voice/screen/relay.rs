//! Sharers to viewers (F120, F125): pure logic, without network.
//! Who receives which frame of a share, when to request a key frame, and
//! what the bitrate cap lets through.
//!
//! - A viewer receives nothing as long as their session is not ready
//!   (connected, with its receiving track); they start with a key
//!   frame, and the share's sound is relayed to them only afterwards.
//! - A key frame is requested when a viewer becomes ready (session
//!   established, reopened, or receiving track added by renegotiation),
//!   on their PLI, and at each switch from one share to another. As long as a
//!   ready viewer waits for it, each frame of the share requests it again, at the
//!   pace of the limiter.
//! - A gap in the flow (frame refused by the cap, or gap in what
//!   the sharer sent) puts all the viewers of the share back to
//!   waiting for a key frame, and requests it: none receives a frame
//!   it could not decode. Likewise when the sharer's session
//!   is reopened.
//! - The cap counts what is relayed: a frame that nobody can
//!   receive does not wear it down, so that an awaited key frame finds room there.

use std::collections::HashMap;
use std::time::Instant;

use disvoice_protocol::{ErrorCode, ShareAudio, UserId, VideoBitrate};

use super::budget::ShareBudget;
use super::keyframe::KeyframeLimiter;

/// What the relay looks at in a frame received from the sharer.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FrameInfo {
    /// Size, in bytes.
    pub(crate) bytes: usize,
    /// Key frame.
    pub(crate) keyframe: bool,
    /// Nothing is missing since the previous frame of the sharer.
    pub(crate) contiguous: bool,
}

/// A relayed share.
#[derive(Debug)]
struct Share {
    /// Viewers, in the order of their arrival.
    viewers: Vec<UserId>,
    /// The share was announced with its sound (F122).
    audio: ShareAudio,
    keyframes: KeyframeLimiter,
    budget: ShareBudget,
}

/// A viewer and the share they watch.
#[derive(Debug, Clone, Copy)]
struct Viewer {
    sharer: UserId,
    /// Has not received a key frame of this share yet.
    needs_keyframe: bool,
}

/// Relayed shares and their viewers.
#[derive(Debug)]
pub(crate) struct Fanout {
    shares: HashMap<UserId, Share>,
    viewers: HashMap<UserId, Viewer>,
    cap: VideoBitrate,
}

impl Fanout {
    /// No share; bitrate cap `cap`.
    pub(crate) fn new(cap: VideoBitrate) -> Self {
        Self {
            shares: HashMap::new(),
            viewers: HashMap::new(),
            cap,
        }
    }

    /// New cap, applied live to all shares.
    pub(crate) fn set_cap(&mut self, cap: VideoBitrate, now: Instant) {
        self.cap = cap;
        for share in self.shares.values_mut() {
            share.budget = ShareBudget::new(cap, now);
        }
    }

    /// `sharer` starts sharing, with or without sound.
    pub(crate) fn start(&mut self, sharer: UserId, audio: ShareAudio, now: Instant) {
        let share = Share {
            viewers: Vec::new(),
            audio,
            keyframes: KeyframeLimiter::default(),
            budget: ShareBudget::new(self.cap, now),
        };
        self.shares.insert(sharer, share);
    }

    /// The share of `sharer` stops: its viewers watch
    /// nothing anymore.
    pub(crate) fn stop(&mut self, sharer: UserId) {
        if let Some(share) = self.shares.remove(&sharer) {
            for viewer in share.viewers {
                self.viewers.remove(&viewer);
            }
        }
    }

    /// `viewer` watches the share of `sharer`, in place of the previous one;
    /// `ready`: their session can already receive, and the key frame is requested.
    pub(crate) fn watch(&mut self, viewer: UserId, sharer: UserId, ready: bool) {
        self.unwatch(viewer);
        let Some(share) = self.shares.get_mut(&sharer) else {
            return;
        };
        share.viewers.push(viewer);
        if ready {
            share.keyframes.ask();
        }
        let watch = Viewer {
            sharer,
            needs_keyframe: true,
        };
        self.viewers.insert(viewer, watch);
    }

    /// `viewer` watches nothing anymore.
    pub(crate) fn unwatch(&mut self, viewer: UserId) {
        let Some(watch) = self.viewers.remove(&viewer) else {
            return;
        };
        if let Some(share) = self.shares.get_mut(&watch.sharer) {
            share.viewers.retain(|other| *other != viewer);
        }
    }

    /// `user` leaves voice: their share stops, they no longer watch.
    pub(crate) fn left(&mut self, user: UserId) {
        self.stop(user);
        self.unwatch(user);
    }

    /// Does `user` share or watch something?
    pub(crate) fn has_use(&self, user: UserId) -> bool {
        self.shares.contains_key(&user) || self.viewers.contains_key(&user)
    }

    /// The session of `viewer` just became ready to receive the frame
    /// (established, reopened, or track added): they restart from a key frame,
    /// requested from the watched share.
    pub(crate) fn viewer_ready(&mut self, viewer: UserId) {
        let Some(watch) = self.viewers.get_mut(&viewer) else {
            return;
        };
        watch.needs_keyframe = true;
        if let Some(share) = self.shares.get_mut(&watch.sharer) {
            share.keyframes.ask();
        }
    }

    /// The session of `sharer` was just established (or reopened after an
    /// ICE loss): its flow restarts from zero, its viewers wait for
    /// a key frame.
    pub(crate) fn sharer_ready(&mut self, sharer: UserId) {
        if let Some(share) = self.shares.get_mut(&sharer) {
            lose_frame(share, &mut self.viewers);
        }
    }

    /// `viewer` signals a lost frame (PLI or FIR): a key frame is
    /// requested from the watched share.
    pub(crate) fn viewer_wants_keyframe(&mut self, viewer: UserId) {
        let Some(watch) = self.viewers.get(&viewer) else {
            return;
        };
        if let Some(share) = self.shares.get_mut(&watch.sharer) {
            share.keyframes.ask();
        }
    }

    /// Viewers to whom to relay a frame of `sharer` received at `now`,
    /// among those whose session is ready (`ready`). Those waiting for
    /// a key frame receive only it; if some are still waiting for it,
    /// it is requested again. A frame refused by the cap, or a gap
    /// in the sharer's flow, puts the whole share back to waiting.
    pub(crate) fn video_targets(
        &mut self,
        sharer: UserId,
        frame: FrameInfo,
        now: Instant,
        ready: impl Fn(UserId) -> bool,
        targets: &mut Vec<UserId>,
    ) {
        let Some(share) = self.shares.get_mut(&sharer) else {
            return;
        };
        if !frame.contiguous && !frame.keyframe {
            lose_frame(share, &mut self.viewers);
            return;
        }
        let first = targets.len();
        let mut still_waiting = false;
        for viewer in &share.viewers {
            let (Some(watch), true) = (self.viewers.get(viewer), ready(*viewer)) else {
                continue;
            };
            if watch.needs_keyframe && !frame.keyframe {
                still_waiting = true;
            } else {
                targets.push(*viewer);
            }
        }
        if targets.len() > first && !share.budget.admit(frame.bytes, now) {
            targets.truncate(first);
            lose_frame(share, &mut self.viewers);
            return;
        }
        for viewer in &targets[first..] {
            if let Some(watch) = self.viewers.get_mut(viewer) {
                watch.needs_keyframe = false;
            }
        }
        if still_waiting {
            share.keyframes.ask();
        } else if frame.keyframe {
            share.keyframes.keyframe_arrived();
        }
    }

    /// Viewers to whom to relay a sound frame of `sharer`, of `bytes`
    /// bytes received at `now`: only if the share was announced with
    /// its sound (F122), to ready viewers (`ready`) who already received
    /// a key frame. The relayed sound counts in the cap without ever being
    /// refused: it is bounded separately (size and pace).
    pub(crate) fn audio_targets(
        &mut self,
        sharer: UserId,
        bytes: usize,
        now: Instant,
        ready: impl Fn(UserId) -> bool,
        targets: &mut Vec<UserId>,
    ) {
        let Some(share) = self.shares.get_mut(&sharer) else {
            return;
        };
        if share.audio != ShareAudio::WithAudio {
            return;
        }
        let first = targets.len();
        let viewers = &self.viewers;
        targets.extend(share.viewers.iter().copied().filter(|viewer| {
            ready(*viewer)
                && viewers
                    .get(viewer)
                    .is_some_and(|watch| !watch.needs_keyframe)
        }));
        if targets.len() > first {
            share.budget.charge(bytes, now);
        }
    }

    /// Sharers to whom to send a key frame request at `now`.
    pub(crate) fn due_keyframe_requests(&self, now: Instant, due: &mut Vec<UserId>) {
        due.extend(
            self.shares
                .iter()
                .filter(|(_, share)| share.keyframes.is_due(now))
                .map(|(sharer, _)| *sharer),
        );
    }

    /// The key frame request of `sharer` went out at `now`.
    pub(crate) fn keyframe_requested(&mut self, sharer: UserId, now: Instant) {
        if let Some(share) = self.shares.get_mut(&sharer) {
            share.keyframes.sent(now);
        }
    }

    /// The session of `sharer` cannot receive the request (absent,
    /// closed or not established): it is abandoned. Its viewers
    /// still wait; its next non-key frame will redo it.
    pub(crate) fn keyframe_undeliverable(&mut self, sharer: UserId) {
        if let Some(share) = self.shares.get_mut(&sharer) {
            share.keyframes.cancel();
        }
    }

    /// Next key frame request waiting for the end of its
    /// interval, after `now`.
    pub(crate) fn next_deadline(&self, now: Instant) -> Option<Instant> {
        self.shares
            .values()
            .filter_map(|share| share.keyframes.deadline(now))
            .min()
    }
}

/// Gap in the flow of `share`: all its viewers wait for a key
/// frame, requested from the sharer if they have one.
fn lose_frame(share: &mut Share, viewers: &mut HashMap<UserId, Viewer>) {
    for viewer in &share.viewers {
        if let Some(watch) = viewers.get_mut(viewer) {
            watch.needs_keyframe = true;
        }
    }
    if !share.viewers.is_empty() {
        share.keyframes.ask();
    }
}

/// Can WebSocket session `serial` open (or renegotiate) the
/// `screen` session? Only if it is the one that occupies the seat in
/// voice (`seat`), and if the user shares or watches (`in_use`).
pub(crate) fn may_open(seat: Option<u64>, serial: u64, in_use: bool) -> Result<(), ErrorCode> {
    if seat == Some(serial) && in_use {
        Ok(())
    } else {
        Err(ErrorCode::InvalidState)
    }
}

#[cfg(test)]
mod tests;

//! Key frame requests made to the senders: pure logic. At most one
//! request every 500 ms per version of a video; a request made too early
//! waits for the end of the interval. A key frame that arrived serves all
//! ready viewers and removes the pending request; it is redone
//! only if one of them is still waiting (`relay`). A request that the
//! sharer cannot receive (session absent or not established) is
//! abandoned: no deadline stays due without effect.
//!
//! A viewer who loses pictures weighs on the others, who receive the key
//! frames too: their own losses obtain at most one every 2 seconds.

use std::time::{Duration, Instant};

/// Minimum interval between two key frame requests of the same version.
pub(crate) const KEYFRAME_INTERVAL: Duration = Duration::from_millis(500);

/// Key frame requests of a version of a video.
#[derive(Debug, Default)]
pub(crate) struct KeyframeLimiter {
    /// Last request sent.
    last_sent: Option<Instant>,
    /// A key frame is wanted.
    pending: bool,
}

impl KeyframeLimiter {
    /// A key frame is wanted (viewer arrived, frame lost).
    pub(crate) fn ask(&mut self) {
        self.pending = true;
    }

    /// Must the request be sent at `now`?
    pub(crate) fn is_due(&self, now: Instant) -> bool {
        self.pending
            && self
                .last_sent
                .is_none_or(|at| now.saturating_duration_since(at) >= KEYFRAME_INTERVAL)
    }

    /// The request went out at `now`.
    pub(crate) fn sent(&mut self, now: Instant) {
        self.pending = false;
        self.last_sent = Some(now);
    }

    /// A key frame arrived: the pending request is served.
    pub(crate) fn keyframe_arrived(&mut self) {
        self.pending = false;
    }

    /// The request cannot go out (the sharer cannot
    /// receive it): it is abandoned. A non-key frame that a viewer
    /// cannot receive will redo it.
    pub(crate) fn cancel(&mut self) {
        self.pending = false;
    }

    /// Instant when a pending request can go out, if it is after
    /// `now`. A request already due has no deadline: it goes out (or is
    /// abandoned) at the next pass, which must not be a wake-up
    /// without effect.
    pub(crate) fn deadline(&self, now: Instant) -> Option<Instant> {
        if !self.pending {
            return None;
        }
        self.last_sent
            .map(|at| at + KEYFRAME_INTERVAL)
            .filter(|deadline| *deadline > now)
    }
}

/// Minimum interval between two key frames obtained by the losses of a
/// viewer.
pub(crate) const LOSS_INTERVAL: Duration = Duration::from_secs(2);

/// Losses this close count as one: the same trouble hits all the videos of a
/// viewer, who notices it at the next picture of each.
const LOSS_ROUND: Duration = Duration::from_millis(100);

/// Key frames obtained by the losses of a viewer.
#[derive(Debug, Default)]
pub(super) struct LossLimiter {
    /// Start of the last round of requests granted.
    round: Option<Instant>,
}

impl LossLimiter {
    /// Round, named by its start, in which a loss noticed at `now` obtains a
    /// key frame, one per video. None: it waits for `deadline`.
    pub(super) fn round(&mut self, now: Instant) -> Option<Instant> {
        let since = self.round.map(|round| now.saturating_duration_since(round));
        if since.is_none_or(|since| since >= LOSS_INTERVAL) {
            self.round = Some(now);
        } else if since.is_some_and(|since| since >= LOSS_ROUND) {
            return None;
        }
        self.round
    }

    /// Instant when a refused loss can be granted, if it is after `now`.
    pub(super) fn deadline(&self, now: Instant) -> Option<Instant> {
        self.round
            .map(|round| round + LOSS_INTERVAL)
            .filter(|deadline| *deadline > now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_losses_of_a_viewer_obtain_one_round_every_two_seconds() {
        let start = Instant::now();
        let mut losses = LossLimiter::default();
        assert_eq!(losses.deadline(start), None);
        assert_eq!(losses.round(start), Some(start));
        let next_video = start + Duration::from_millis(70);
        assert_eq!(losses.round(next_video), Some(start), "same trouble");
        let again = start + Duration::from_millis(400);
        assert_eq!(losses.round(again), None);
        assert_eq!(losses.deadline(again), Some(start + LOSS_INTERVAL));
        let later = start + LOSS_INTERVAL;
        assert_eq!(losses.deadline(later), None);
        assert_eq!(losses.round(later), Some(later));
        assert_eq!(losses.round(later + Duration::from_secs(1)), None);
    }

    #[test]
    fn at_most_one_request_per_interval() {
        let start = Instant::now();
        let mut limiter = KeyframeLimiter::default();
        assert!(!limiter.is_due(start), "nothing is requested");
        limiter.ask();
        assert!(limiter.is_due(start), "first request immediate");
        limiter.sent(start);
        assert!(!limiter.is_due(start));
        // Two more viewers during the interval: a single request,
        // at its end.
        limiter.ask();
        limiter.ask();
        let early = start + Duration::from_millis(499);
        assert!(!limiter.is_due(early));
        assert_eq!(limiter.deadline(early), Some(start + KEYFRAME_INTERVAL));
        let due = start + KEYFRAME_INTERVAL;
        assert!(limiter.is_due(due));
        assert_eq!(limiter.deadline(due), None, "due: no deadline");
        limiter.sent(due);
        assert_eq!(limiter.deadline(due), None);
        assert!(!limiter.is_due(due + Duration::from_secs(5)));
    }

    #[test]
    fn an_arrived_keyframe_serves_the_pending_request() {
        let start = Instant::now();
        let mut limiter = KeyframeLimiter::default();
        limiter.ask();
        limiter.sent(start);
        limiter.ask();
        // The key frame of the first request serves everyone.
        limiter.keyframe_arrived();
        assert!(!limiter.is_due(start + Duration::from_secs(1)));
        assert_eq!(limiter.deadline(start), None);
    }

    /// A request that the sharer cannot receive leaves neither a
    /// due request nor a past deadline (the task would spin idle).
    #[test]
    fn an_undeliverable_request_leaves_nothing_due() {
        let start = Instant::now();
        let mut limiter = KeyframeLimiter::default();
        limiter.ask();
        limiter.sent(start);
        limiter.ask();
        let late = start + Duration::from_secs(3);
        assert_eq!(limiter.deadline(late), None, "deadline passed");
        assert!(limiter.is_due(late));
        limiter.cancel();
        assert!(!limiter.is_due(late));
        assert_eq!(limiter.deadline(late), None);
        // Requested again later, it goes out normally.
        limiter.ask();
        assert!(limiter.is_due(late));
    }
}

//! Key frame requests made to the sharer: pure logic. At most one
//! request every 500 ms per share; a request made too early
//! waits for the end of the interval. A key frame that arrived serves all
//! ready viewers and removes the pending request; it is redone
//! only if one of them is still waiting (`relay`). A request that the
//! sharer cannot receive (session absent or not established) is
//! abandoned: no deadline stays due without effect.

use std::time::{Duration, Instant};

/// Minimum interval between two key frame requests of the same share.
pub(crate) const KEYFRAME_INTERVAL: Duration = Duration::from_millis(500);

/// Key frame requests of a share.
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

#[cfg(test)]
mod tests {
    use super::*;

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

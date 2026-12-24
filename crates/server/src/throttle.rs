//! Anti-flooding: a burst of frames, then a sustained rate.
//!
//! - WebSocket: beyond it, a session's frames are handled late
//!   (without error); a normal client never sees it, a client that
//!   floods the server is slowed down, and the pressure goes back up to it through
//!   TCP ([`Throttle::admit`]).
//! - Audio: beyond it, a participant's frames are dropped instead of being
//!   relayed to the whole channel ([`Throttle::try_admit`]).
//! - Screen share: the same rule counts bytes instead of frames
//!   ([`Throttle::try_admit_many`], see `voice::screen::budget`).
//!
//! GCRA algorithm ("leaky bucket"), pure logic: the instant is passed as a
//! parameter, to test without waiting.

use std::time::{Duration, Instant};

/// Burst and rate allowed to a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ThrottlePolicy {
    /// Frames accepted in a row without waiting.
    pub(crate) burst: u32,
    /// Frames per second once the burst is used up.
    pub(crate) per_second: u32,
}

impl ThrottlePolicy {
    /// WebSocket frames of a session: wide for a human (chat, voice,
    /// administration), narrow for a robot.
    pub(crate) const SIGNALING: Self = Self {
        burst: 40,
        per_second: 10,
    };

    /// Audio frames relayed from a participant: 50 per second in
    /// normal time (one every 20 ms), with margin for jitter.
    /// Beyond that, a client could make the whole channel relay an unbounded flow.
    pub(crate) const MEDIA: Self = Self {
        burst: 50,
        per_second: 60,
    };
}

/// Pace of a session.
#[derive(Debug)]
pub(crate) struct Throttle {
    /// Gap between two frames at the sustained rate.
    interval: Duration,
    /// Advance tolerated on this rate: the burst.
    tolerance: Duration,
    /// Theoretical instant of the next frame at the sustained rate.
    next: Instant,
}

impl Throttle {
    /// New pace: the whole burst is available at `now`.
    pub(crate) fn new(policy: ThrottlePolicy, now: Instant) -> Self {
        let interval = Duration::from_secs(1) / policy.per_second.max(1);
        Self {
            interval,
            tolerance: interval * policy.burst.max(1).saturating_sub(1),
            next: now,
        }
    }

    /// Counts a frame received at `now`; returns the delay to wait before
    /// processing it (zero as long as the session stays within its burst).
    pub(crate) fn admit(&mut self, now: Instant) -> Duration {
        let theoretical = self.next.max(now);
        let wait = self.wait(theoretical, now);
        self.next = theoretical + self.interval;
        wait
    }

    /// Accepts a frame received at `now` if it fits in the pace; a
    /// refused frame does not count.
    pub(crate) fn try_admit(&mut self, now: Instant) -> bool {
        self.try_admit_many(now, 1)
    }

    /// Accepts `count` units at once (the bytes of an image) if they
    /// fit entirely in the burst, current debt included;
    /// refused, they do not count. A packet larger than the burst
    /// therefore never passes.
    pub(crate) fn try_admit_many(&mut self, now: Instant, count: u32) -> bool {
        let accepted = self.fits(now, count);
        if accepted {
            self.charge(now, count);
        }
        accepted
    }

    /// Would `count` units received at `now` be accepted? Counts nothing.
    pub(crate) fn fits(&self, now: Instant, count: u32) -> bool {
        let last_unit = self.next.max(now) + self.interval * count.saturating_sub(1);
        count > 0 && self.wait(last_unit, now).is_zero()
    }

    /// Counts `count` units received at `now` without ever refusing them (which
    /// is already bounded elsewhere): they deepen the debt of the following ones.
    pub(crate) fn charge(&mut self, now: Instant, count: u32) {
        self.next = self.next.max(now) + self.interval * count;
    }

    /// Wait imposed on a frame whose theoretical instant is `theoretical`.
    fn wait(&self, theoretical: Instant, now: Instant) -> Duration {
        theoretical
            .checked_sub(self.tolerance)
            .map_or(Duration::ZERO, |earliest| {
                earliest.saturating_duration_since(now)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POLICY: ThrottlePolicy = ThrottlePolicy {
        burst: 4,
        per_second: 10,
    };

    #[test]
    fn burst_passes_then_the_rate_applies() {
        let start = Instant::now();
        let mut throttle = Throttle::new(POLICY, start);
        for _ in 0..4 {
            assert_eq!(throttle.admit(start), Duration::ZERO);
        }
        assert_eq!(throttle.admit(start), Duration::from_millis(100));
        assert_eq!(throttle.admit(start), Duration::from_millis(200));
    }

    #[test]
    fn a_steady_pace_under_the_rate_never_waits() {
        let start = Instant::now();
        let mut throttle = Throttle::new(POLICY, start);
        for step in 0..100 {
            let now = start + Duration::from_millis(100) * step;
            assert_eq!(throttle.admit(now), Duration::ZERO);
        }
    }

    #[test]
    fn refused_frames_do_not_count() {
        let start = Instant::now();
        let mut throttle = Throttle::new(POLICY, start);
        let accepted = (0..100).filter(|_| throttle.try_admit(start)).count();
        assert_eq!(accepted, 4);
        // A continuous flow does not wear out the pace: the next frame, on
        // time, passes.
        assert!(throttle.try_admit(start + Duration::from_millis(100)));
        assert!(!throttle.try_admit(start + Duration::from_millis(100)));
    }

    #[test]
    fn many_units_count_as_much_as_single_ones() {
        let start = Instant::now();
        let mut throttle = Throttle::new(POLICY, start);
        assert!(throttle.try_admit_many(start, 4));
        // Burst used up at once: the rest waits for the sustained rate.
        assert!(!throttle.try_admit(start));
        assert!(throttle.try_admit(start + Duration::from_millis(100)));
        // Debt and packet together never exceed the burst.
        let later = start + Duration::from_secs(10);
        assert!(throttle.try_admit_many(later, 3));
        assert!(!throttle.try_admit_many(later, 2));
        assert!(throttle.try_admit_many(later, 1));
        assert!(throttle.try_admit_many(later + Duration::from_millis(200), 2));
    }

    #[test]
    fn a_packet_larger_than_the_burst_never_passes() {
        let start = Instant::now();
        let mut throttle = Throttle::new(POLICY, start);
        assert!(!throttle.try_admit_many(start, 5));
        assert!(!throttle.try_admit_many(start + Duration::from_secs(60), 5));
        assert!(throttle.try_admit_many(start, 4));
    }

    #[test]
    fn charged_units_are_never_refused_but_delay_the_next_ones() {
        let start = Instant::now();
        let mut throttle = Throttle::new(POLICY, start);
        throttle.charge(start, 6);
        assert!(!throttle.try_admit(start));
        // Debt of 6 frames, burst of 4: the next one passes at 300 ms.
        assert!(!throttle.try_admit(start + Duration::from_millis(250)));
        assert!(throttle.try_admit(start + Duration::from_millis(300)));
    }

    #[test]
    fn the_burst_comes_back_after_a_pause() {
        let start = Instant::now();
        let mut throttle = Throttle::new(POLICY, start);
        for _ in 0..6 {
            throttle.admit(start);
        }
        let later = start + Duration::from_secs(1);
        for _ in 0..4 {
            assert_eq!(throttle.admit(later), Duration::ZERO);
        }
        assert!(throttle.admit(later) > Duration::ZERO);
    }
}

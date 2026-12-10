//! Pacing of captured frames (pure function): Windows.Graphics.Capture
//! returns a frame at each screen refresh (60, 144 Hz…); only
//! the requested rate is kept, as an exact average, with no burst after
//! a pause (frozen screen: no frame arrives).

use std::time::Duration;

/// Advance tolerated on the deadline, as a fraction of the interval: a frame
/// slightly early is kept rather than waiting for the next.
const EARLY_FRACTION: u32 = 4;

/// Decides which frames to keep.
#[derive(Debug, Clone, Copy)]
pub(super) struct FramePacer {
    interval: Duration,
    deadline: Option<Duration>,
}

impl FramePacer {
    /// At most `frame_rate` frames per second (at least one).
    pub(super) fn new(frame_rate: u32) -> Self {
        Self {
            interval: Duration::from_secs(1) / frame_rate.max(1),
            deadline: None,
        }
    }

    /// Keep the frame that arrived at instant `at`?
    pub(super) fn admit(&mut self, at: Duration) -> bool {
        let early = self.interval / EARLY_FRACTION;
        match self.deadline {
            Some(deadline) if at + early < deadline => false,
            Some(deadline) => {
                // After a pause, the deadline restarts from the kept frame.
                self.deadline = Some((deadline + self.interval).max(at + self.interval - early));
                true
            }
            None => {
                self.deadline = Some(at + self.interval);
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(frame_rate: u32, refresh_hz: u32, seconds: u32) -> usize {
        let mut pacer = FramePacer::new(frame_rate);
        let period = Duration::from_secs(1) / refresh_hz;
        (0..refresh_hz * seconds)
            .filter(|index| pacer.admit(period * *index))
            .count()
    }

    #[test]
    fn the_requested_rate_is_kept_whatever_the_refresh_rate() {
        for refresh in [60, 75, 120, 144, 165, 240] {
            let count = kept(30, refresh, 10);
            assert!((299..=301).contains(&count), "{refresh} Hz: {count}");
        }
        assert_eq!(kept(60, 60, 10), 600);
        // Screen slower than the requested rate: everything is kept.
        assert_eq!(kept(60, 30, 10), 300);
    }

    #[test]
    fn no_burst_after_a_pause() {
        let mut pacer = FramePacer::new(30);
        assert!(pacer.admit(Duration::ZERO));
        // Nothing for 5 s, then frames at 144 Hz.
        let start = Duration::from_secs(5);
        let period = Duration::from_secs(1) / 144;
        let burst = (0..36)
            .filter(|index| pacer.admit(start + period * *index))
            .count();
        assert!(burst <= 9, "{burst}");
    }
}

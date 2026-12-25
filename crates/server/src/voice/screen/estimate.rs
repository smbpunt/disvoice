//! What the link of a viewer allows (F487), from the estimates of str0m: pure
//! logic. An estimate falls under what is being sent at the least jitter of
//! the link or of a loaded machine, until a probe corrects it: only the best
//! one of the last moments tells a slow link from a hiccup.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Time during which an estimate still counts once another replaced it: that
/// of several probes (`downlink`).
const WINDOW: Duration = Duration::from_secs(2);

/// Estimates of a link, in kbit/s.
#[derive(Debug, Default)]
pub(crate) struct Estimates {
    /// The current one last, before it those better than all that followed,
    /// each with the last instant it was the current one.
    better: VecDeque<(Instant, u32)>,
}

impl Estimates {
    /// The current one is `kbps` from `now` on.
    pub(crate) fn record(&mut self, kbps: u32, now: Instant) {
        if let Some((last, _)) = self.better.back_mut() {
            *last = now;
        }
        while self.better.back().is_some_and(|(_, last)| *last <= kbps) {
            self.better.pop_back();
        }
        self.better.push_back((now, kbps));
    }

    /// Forgets those that no longer count at `now`.
    pub(crate) fn forget(&mut self, now: Instant) {
        while self.better.len() > 1
            && let Some((last, _)) = self.better.front()
            && now.saturating_duration_since(*last) >= WINDOW
        {
            self.better.pop_front();
        }
    }

    /// Best one of the last moments; `None`: nothing known.
    pub(crate) fn best(&self) -> Option<u32> {
        self.better.front().map(|(_, kbps)| *kbps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    /// A fall counts once nothing better was seen for two seconds, however
    /// often the estimate changes in the meantime.
    #[test]
    fn a_fall_that_does_not_last_is_not_seen() {
        let start = Instant::now();
        let mut estimates = Estimates::default();
        let best = |estimates: &mut Estimates, millis| {
            estimates.forget(at(start, millis));
            estimates.best()
        };
        assert_eq!(best(&mut estimates, 0), None);
        estimates.record(5_000, start);
        assert_eq!(best(&mut estimates, 60_000), Some(5_000), "current");
        let fall = 60_000;
        for step in 0u32..40 {
            let now = at(start, fall + u64::from(step) * 40);
            estimates.record(500 + step % 7, now);
        }
        assert_eq!(best(&mut estimates, fall + 1_999), Some(5_000));
        assert_eq!(best(&mut estimates, fall + 2_000), Some(506));
        // A probe finds the link again: at once.
        estimates.record(4_000, at(start, fall + 2_100));
        assert_eq!(best(&mut estimates, fall + 2_100), Some(4_000));
        estimates.record(600, at(start, fall + 2_200));
        assert_eq!(best(&mut estimates, fall + 4_199), Some(4_000));
        assert_eq!(best(&mut estimates, fall + 4_200), Some(600));
    }
}

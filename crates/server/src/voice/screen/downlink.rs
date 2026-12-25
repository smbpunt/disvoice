//! Bitrate looked for on the link of a viewer (`Bwe::set_bitrate`), pure
//! logic. str0m probes the link when the desired bitrate grows, never when it
//! repeats: as long as the estimate stays under it, a new probe is asked for
//! by lowering the desired bitrate for one turn. Without it, the videos of a
//! viewer lowered once (F487) would never come back up (measured by T164).

use std::time::{Duration, Instant};

use super::fit::Desired;

/// Interval between two probes while the estimate is under what is desired.
const PROBE_INTERVAL: Duration = Duration::from_secs(2);

/// The same when everything is served as asked, and the estimate only covers
/// less than all the full versions: a probe fills for a moment the queue of the
/// link, which the voices share.
const SPARE_INTERVAL: Duration = Duration::from_secs(15);

/// The same when something is happening: the estimate has just fallen, and a
/// hiccup must be told from a slow link before anything is served in less; or
/// a probe has just found more, and the next one may find twice as much.
const CLOSE_INTERVAL: Duration = Duration::from_millis(500);

/// Time during which the probes are that close.
const CLOSE_FOR: Duration = Duration::from_secs(2);

/// Desired bitrates of the session of a viewer and its estimate, in kbit/s.
#[derive(Debug, Default)]
pub(super) struct Downlink {
    desired: Desired,
    estimate: Option<u32>,
    /// The estimate is under what is desired.
    short: bool,
    /// Last change of the desired bitrate, or last probe asked for.
    probed_at: Option<Instant>,
    /// Estimate at that moment, or when it fell since.
    probed_from: u32,
    /// The probes asked for before this instant are close.
    close_until: Option<Instant>,
}

impl Downlink {
    /// Bitrates desired from `now` on; their growth is itself a probe.
    pub(super) fn desire(&mut self, desired: Desired, now: Instant) {
        self.desired = desired;
        self.probed_at = Some(now);
        self.compare(now);
    }

    /// Bitrate desired.
    pub(super) fn desired(&self) -> u32 {
        self.desired.full
    }

    /// Estimate of the link from `now` on.
    pub(super) fn estimated(&mut self, kbps: u32, now: Instant) {
        self.estimate = Some(kbps);
        self.compare(now);
    }

    fn compare(&mut self, now: Instant) {
        let Some(estimate) = self.estimate else {
            return;
        };
        let short = estimate < self.desired.full;
        let fell = short && !self.short;
        let found_more = estimate > self.probed_from.saturating_mul(3) / 2;
        if fell || found_more {
            self.probed_from = estimate;
            self.close_until = Some(now + CLOSE_FOR);
        }
        self.short = short;
    }

    /// Instant of the next probe; `None`: the link is known to be enough, or
    /// nothing is known of it yet.
    pub(super) fn deadline(&self) -> Option<Instant> {
        let probed_at = self.probed_at.filter(|_| self.short)?;
        let close = self.close_until.is_some_and(|until| probed_at < until);
        let interval = if close {
            CLOSE_INTERVAL
        } else if self.estimate < Some(self.desired.asked) {
            PROBE_INTERVAL
        } else {
            SPARE_INTERVAL
        };
        Some(probed_at + interval)
    }

    /// If a probe is due at `now`: the bitrate, under the estimate, to desire
    /// for one turn before [`Self::desired`] again.
    pub(super) fn probe(&mut self, now: Instant) -> Option<u32> {
        if self.deadline()? > now {
            return None;
        }
        self.probed_at = Some(now);
        let estimate = self.estimate?;
        self.probed_from = estimate;
        Some(estimate / 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Instants of the probes asked for between these, in milliseconds.
    fn probes(downlink: &mut Downlink, start: Instant, from: u64, to: u64) -> Vec<u64> {
        let due = |millis: &u64| {
            let low = downlink.probe(start + Duration::from_millis(*millis));
            assert!(low.is_none_or(|low| low < 900));
            low.is_some()
        };
        (from..to).step_by(100).filter(due).collect()
    }

    fn desired(asked: u32, full: u32) -> Desired {
        Desired { asked, full }
    }

    /// All that is asked for is served, in light version: the link is only
    /// looked at once in a while.
    #[test]
    fn a_link_that_is_enough_for_what_is_asked_is_hardly_probed() {
        let start = Instant::now();
        let mut downlink = Downlink::default();
        downlink.desire(desired(800, 5_000), start);
        downlink.estimated(850, start);
        let found = probes(&mut downlink, start, 0, 40_000);
        assert_eq!(found, [500, 1_000, 1_500, 2_000, 17_000, 32_000]);
    }

    #[test]
    fn a_short_link_is_probed_until_it_is_enough() {
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        let mut downlink = Downlink::default();
        downlink.desire(desired(5_000, 5_000), start);
        assert_eq!(downlink.deadline(), None, "nothing known of the link");
        // Closely at first, then once in a while.
        downlink.estimated(900, start);
        let found = probes(&mut downlink, start, 0, 9_000);
        assert_eq!(found, [500, 1_000, 1_500, 2_000, 4_000, 6_000, 8_000]);
        assert_eq!(downlink.desired(), 5_000);
        // A probe that finds much more calls for the next one.
        downlink.estimated(1_000, at(9_000));
        assert_eq!(downlink.deadline(), Some(at(10_000)), "no more than noise");
        downlink.estimated(1_700, at(9_000));
        let found = probes(&mut downlink, start, 9_000, 14_000);
        assert_eq!(found, [9_000, 9_500, 10_000, 10_500, 11_000, 13_000]);
        downlink.estimated(5_000, at(14_000));
        assert_eq!(downlink.deadline(), None);
        // The link gets worse, then nothing is watched any more.
        downlink.estimated(900, at(20_000));
        assert!(downlink.deadline().is_some_and(|due| due <= at(20_000)));
        downlink.desire(Desired::default(), at(20_000));
        assert!(probes(&mut downlink, start, 20_000, 30_000).is_empty());
    }
}

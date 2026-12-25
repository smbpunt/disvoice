//! Bitrate looked for on the link of a viewer (`Bwe::set_bitrate`), pure
//! logic. str0m probes the link when the desired bitrate grows, never when it
//! repeats: as long as the estimate stays under it, a new probe is asked for
//! by lowering the desired bitrate for one turn. Without it, the videos of a
//! viewer lowered once (F487) would never come back up (measured by T164).
//!
//! str0m does not probe either while it holds the link for congested, which
//! only the reports of the viewer can deny. When all their videos are cut,
//! nothing is sent, nothing is reported, and it would hold it for congested
//! for ever. With only a sound sent, the reports tell so little that it can
//! last as well. The estimation is then started again.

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

/// Probes in a row without a new estimate, after which the estimation is
/// started again: nothing was sent, so nothing can be reported.
const UNANSWERED_IDLE: u32 = 2;

/// The same when something is sent. The estimate of a link that is really slow
/// does not change either, and must not be started again all the time.
const UNANSWERED_BUSY: u32 = 8;

/// How to look for a better link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Probe {
    /// By desiring this bitrate, under the estimate, for one turn before
    /// [`Downlink::desired`] again.
    Grow(u32),
    /// By starting the estimation again from this one, the last known.
    Restart(u32),
}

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
    /// Probes asked for since the last estimate.
    unanswered: u32,
    /// Among them, those asked for since something was last sent.
    idle: u32,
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
        self.answered();
        self.compare(now);
    }

    /// A picture or a sound leaves for the viewer, who will report it.
    pub(super) fn relayed(&mut self) {
        self.idle = 0;
    }

    /// The probes are counted again from here.
    fn answered(&mut self) {
        self.unanswered = 0;
        self.idle = 0;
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

    /// Last estimate of the link.
    #[cfg(test)]
    pub(super) fn estimate(&self) -> Option<u32> {
        self.estimate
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

    /// The probe to make, if one is due at `now`.
    pub(super) fn probe(&mut self, now: Instant) -> Option<Probe> {
        if self.deadline()? > now {
            return None;
        }
        self.probed_at = Some(now);
        let estimate = self.estimate?;
        self.probed_from = estimate;
        let silent = self.idle >= UNANSWERED_IDLE || self.unanswered >= UNANSWERED_BUSY;
        // Served as asked, the viewer waits for nothing.
        if silent && estimate < self.desired.asked {
            self.answered();
            return Some(Probe::Restart(estimate));
        }
        self.unanswered += 1;
        self.idle += 1;
        Some(Probe::Grow(estimate / 2))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Instants of the probes asked for between these, in milliseconds, while
    /// something is sent; the estimation is not started again.
    fn probes(downlink: &mut Downlink, start: Instant, from: u64, to: u64) -> Vec<u64> {
        let due = |millis: &u64| {
            downlink.relayed();
            match downlink.probe(start + Duration::from_millis(*millis)) {
                Some(Probe::Grow(low)) => {
                    assert!(low < 900);
                    true
                }
                Some(Probe::Restart(_)) => panic!("started again"),
                None => false,
            }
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

    /// Two probes without an answer while nothing is sent: the estimation
    /// starts again, and so on until an estimate comes.
    #[test]
    fn a_link_that_says_nothing_any_more_is_estimated_again() {
        let start = Instant::now();
        let mut downlink = Downlink::default();
        downlink.desire(desired(5_000, 5_000), start);
        downlink.estimated(200, start);
        let mut now = start;
        let mut next = |downlink: &mut Downlink| {
            now = downlink.deadline().unwrap().max(now);
            downlink.probe(now).unwrap()
        };
        for _ in 0..2 {
            assert_eq!(next(&mut downlink), Probe::Grow(100));
            assert_eq!(next(&mut downlink), Probe::Grow(100));
            assert_eq!(next(&mut downlink), Probe::Restart(200));
        }
        assert_eq!(next(&mut downlink), Probe::Grow(100));
        assert_eq!(next(&mut downlink), Probe::Grow(100));
        downlink.estimated(400, start);
        assert_eq!(next(&mut downlink), Probe::Grow(200), "answered");
    }

    /// A sound sent does not prevent it, it only takes longer.
    #[test]
    fn a_link_that_says_nothing_of_a_sound_is_estimated_again() {
        let start = Instant::now();
        let mut downlink = Downlink::default();
        downlink.desire(desired(5_000, 5_000), start);
        downlink.estimated(200, start);
        for round in 0..2 {
            for probe in 0..=UNANSWERED_BUSY {
                downlink.relayed();
                let now = downlink.deadline().unwrap();
                let expected = if probe < UNANSWERED_BUSY {
                    Probe::Grow(100)
                } else {
                    Probe::Restart(200)
                };
                assert_eq!(downlink.probe(now), Some(expected), "{round}, {probe}");
            }
        }
    }
}

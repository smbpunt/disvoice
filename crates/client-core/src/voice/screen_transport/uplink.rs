//! Upstream bitrate asked of str0m (`Bwe::set_bitrate`), pure logic: what we
//! would like to send, and when to look again for more. str0m probes the
//! link when the desired bitrate grows, never when it repeats: as long as the
//! estimate stays under it, a new probe is asked for by lowering the desired
//! bitrate for one turn (measured by T164: the full bitrate in 2 to 5.5 s,
//! without loss).

use std::time::{Duration, Instant};

/// Interval between two probes while the estimate is under what is desired.
const PROBE_INTERVAL: Duration = Duration::from_millis(500);

/// Desired bitrate of the session and its estimate, in kbit/s.
#[derive(Debug, Default)]
pub(super) struct Uplink {
    desired: u32,
    estimate: Option<u32>,
    /// Last growth of the desired bitrate, or last probe asked for.
    probed_at: Option<Instant>,
}

impl Uplink {
    /// Bitrate wanted from now on; `false` if it already was. Its growth is
    /// itself a probe.
    pub(super) fn desire(&mut self, kbps: u32, now: Instant) -> bool {
        if kbps == self.desired {
            return false;
        }
        self.desired = kbps;
        self.probed_at = Some(now);
        true
    }

    /// Bitrate wanted.
    pub(super) fn desired(&self) -> u32 {
        self.desired
    }

    /// Estimate of the link, once something was sent.
    pub(super) fn estimated(&mut self, kbps: u32) {
        self.estimate = Some(kbps);
    }

    /// Last estimate, in kbit/s.
    pub(super) fn estimate(&self) -> Option<u32> {
        self.estimate
    }

    /// Instant of the next probe; `None`: the link is known to be enough, or
    /// nothing is known of it yet.
    pub(super) fn deadline(&self) -> Option<Instant> {
        let short = self.estimate.is_some_and(|kbps| kbps < self.desired);
        self.probed_at
            .filter(|_| short)
            .map(|at| at + PROBE_INTERVAL)
    }

    /// If a probe is due at `now`: the bitrate, under the estimate, to desire
    /// for one turn before [`Self::desired`] again.
    pub(super) fn probe(&mut self, now: Instant) -> Option<u32> {
        if self.deadline()? > now {
            return None;
        }
        self.probed_at = Some(now);
        self.estimate.map(|kbps| kbps / 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_link_is_probed_until_it_is_enough() {
        let start = Instant::now();
        let mut uplink = Uplink::default();
        assert_eq!(uplink.deadline(), None);
        // Light version alone, on a link that gives more.
        assert!(uplink.desire(1_000, start));
        assert_eq!(uplink.deadline(), None, "nothing known of the link");
        uplink.estimated(1_400);
        assert_eq!(uplink.deadline(), None, "enough");
        // The full version is wanted: its growth probes, then again every
        // half second as long as the estimate stays short.
        assert!(uplink.desire(4_800, start));
        assert!(!uplink.desire(4_800, start + PROBE_INTERVAL / 2));
        let due = start + PROBE_INTERVAL;
        assert_eq!(uplink.deadline(), Some(due));
        assert_eq!(uplink.probe(due - Duration::from_millis(1)), None);
        assert_eq!(uplink.probe(due), Some(700));
        assert_eq!(uplink.desired(), 4_800);
        assert_eq!(uplink.deadline(), Some(due + PROBE_INTERVAL));
        uplink.estimated(3_000);
        assert_eq!(uplink.probe(due + PROBE_INTERVAL), Some(1_500));
        uplink.estimated(4_800);
        assert_eq!(uplink.deadline(), None);
        assert_eq!(uplink.probe(due + PROBE_INTERVAL * 9), None);
        // The link gets worse, then nobody watches any more.
        uplink.estimated(2_000);
        assert!(uplink.deadline().is_some());
        assert!(uplink.desire(0, due));
        assert_eq!(uplink.deadline(), None);
    }
}

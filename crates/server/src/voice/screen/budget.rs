//! Bitrate of a share capped by the server setting (F125): pure
//! logic. The sharer's frames beyond the cap are ignored, like the audio
//! pace: a frame passes if it fits entirely in one second
//! of cap (the burst), debt of the previous ones included. A frame larger
//! than one second of cap therefore never passes. The share's sound,
//! bounded separately (size and pace), counts in the same debt
//! but is never ignored on that account: it is the frame that gives way.

use std::time::Instant;

use disvoice_protocol::VideoBitrate;

use crate::throttle::{Throttle, ThrottlePolicy};

/// Bytes per second for a bitrate in kbit/s.
const BYTES_PER_KBIT: u32 = 1000 / 8;

/// Bitrate allowed to a share.
#[derive(Debug)]
pub(crate) struct ShareBudget {
    bytes: Throttle,
}

impl ShareBudget {
    /// Budget full at `now`, at cap `cap`.
    pub(crate) fn new(cap: VideoBitrate, now: Instant) -> Self {
        let per_second = cap.kbps().saturating_mul(BYTES_PER_KBIT);
        let policy = ThrottlePolicy {
            burst: per_second,
            per_second,
        };
        Self {
            bytes: Throttle::new(policy, now),
        }
    }

    /// Accepts a frame of `bytes` bytes received at `now` if it fits in
    /// the cap; a refused frame does not count.
    pub(crate) fn admit(&mut self, bytes: usize, now: Instant) -> bool {
        u32::try_from(bytes).is_ok_and(|count| self.bytes.try_admit_many(now, count))
    }

    /// Counts a relayed sound frame, without ever refusing it.
    pub(crate) fn charge(&mut self, bytes: usize, now: Instant) {
        self.bytes
            .charge(now, u32::try_from(bytes).unwrap_or(u32::MAX));
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// Bytes accepted from a flow of `kbps` during `seconds`, in frames of
    /// 30 per second, under the cap `cap`.
    fn accepted(cap: u32, kbps: u32, seconds: u32) -> u64 {
        let start = Instant::now();
        let mut budget = ShareBudget::new(VideoBitrate::from_kbps(cap).unwrap(), start);
        let frame = usize::try_from(kbps * BYTES_PER_KBIT / 30).unwrap();
        (0..seconds * 30)
            .filter(|index| {
                let now = start + Duration::from_secs(1) * *index / 30;
                budget.admit(frame, now)
            })
            .map(|_| frame as u64)
            .sum()
    }

    /// F125: a share under the cap passes entirely.
    #[test]
    fn a_share_under_the_cap_passes_whole() {
        let sent = u64::from(6000 * BYTES_PER_KBIT) * 10;
        assert_eq!(accepted(8000, 6000, 10), sent);
    }

    /// F125: above it, the surplus is ignored; the cap remains on
    /// average, plus one second of burst at most.
    #[test]
    fn a_share_over_the_cap_is_held_to_it() {
        let got = accepted(2000, 8000, 10);
        let cap_bytes = u64::from(2000 * BYTES_PER_KBIT);
        assert!(got <= cap_bytes * 11, "{got}");
        assert!(got >= cap_bytes * 9, "{got}");
    }

    /// The burst is one second of cap, debt included: a frame
    /// that would make it exceed is refused.
    #[test]
    fn debt_and_frame_never_exceed_one_second_of_cap() {
        let start = Instant::now();
        let mut budget = ShareBudget::new(VideoBitrate::from_kbps(1000).unwrap(), start);
        assert!(budget.admit(100_000, start));
        assert!(!budget.admit(30_000, start));
        assert!(budget.admit(25_000, start));
        // 40 ms later, 5,000 bytes are paid back.
        assert!(!budget.admit(5_001, start + Duration::from_millis(40)));
        assert!(budget.admit(5_000, start + Duration::from_millis(40)));
    }

    /// Sound counts in the debt without ever being refused.
    #[test]
    fn share_sound_is_charged_never_refused() {
        let start = Instant::now();
        let mut budget = ShareBudget::new(VideoBitrate::from_kbps(1000).unwrap(), start);
        assert!(budget.admit(125_000, start));
        budget.charge(1_275, start);
        assert!(!budget.admit(1, start + Duration::from_millis(10)));
        // 1,275 + 1 bytes of debt paid back in 10.208 ms.
        assert!(budget.admit(1, start + Duration::from_millis(11)));
    }

    /// A key frame (large isolated frame) fits in the burst.
    #[test]
    fn a_keyframe_fits_in_the_burst() {
        let start = Instant::now();
        let mut budget = ShareBudget::new(VideoBitrate::DEFAULT, start);
        assert!(budget.admit(400_000, start));
        assert!(budget.admit(25_000, start + Duration::from_millis(33)));
    }

    /// A frame larger than one second of cap never passes.
    #[test]
    fn a_frame_over_one_second_of_cap_is_refused() {
        let start = Instant::now();
        let mut budget = ShareBudget::new(VideoBitrate::from_kbps(1000).unwrap(), start);
        assert!(!budget.admit(125_001, start));
        assert!(budget.admit(125_000, start));
    }
}

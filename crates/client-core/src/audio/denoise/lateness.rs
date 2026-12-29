//! When "Advanced" is too slow to be kept (F126). Pure type: the instants
//! come from the caller.
//!
//! A late block costs nothing by itself: "Standard" stands in for it. What
//! ends "Advanced" is a machine that no longer keeps up. The values below come
//! from a measurement (2026-12-29, M3 Pro, 11 cores, a block every 10 ms for
//! 40 to 60 s under each load). Up to a load of 100, or with this project
//! compiling beside it: three late spans at most in 5 seconds, "Standard"
//! standing in for 3 % of them. From a load of 135 on: at least 25, for 23 %
//! to 68 % of the worst 5 seconds. The limit stands between the two.

use std::time::Duration;

/// Maximum wait for the answer to a block. Under the 10 ms the block lasts:
/// even if every block waited that long, the processing thread would keep up
/// with the microphone, and the speaker, fed 10 ms ahead by the same thread,
/// would not run dry. DeepFilterNet answers in 0.5 ms.
pub(crate) const REPLY_PATIENCE: Duration = Duration::from_millis(8);

/// A delay that lasts counts once per span, and close ones count together: a
/// single stall is one incident, whatever the number of blocks it covers. It
/// is what one late block costs: itself, a block skipped, three blocks of
/// priming.
pub(crate) const LATE_SPAN: Duration = Duration::from_millis(50);

/// Late spans from which "Advanced" stops, if they fall within
/// [`LATE_WINDOW`]: a tenth of the voice left to "Standard".
pub(crate) const LATE_LIMIT: usize = 10;

/// See [`LATE_LIMIT`].
pub(crate) const LATE_WINDOW: Duration = Duration::from_secs(5);

/// The last late spans.
#[derive(Debug, Default)]
pub(super) struct Lateness {
    /// Their starts, the oldest at `oldest` once all are filled.
    starts: [Option<Duration>; LATE_LIMIT],
    oldest: usize,
    /// Start of the current span, counted or excused.
    span: Option<Duration>,
}

impl Lateness {
    /// A block is late at `now`; `true` if the reducer no longer keeps up.
    pub(super) fn late(&mut self, now: Duration) -> bool {
        if self
            .span
            .is_some_and(|start| now.saturating_sub(start) < LATE_SPAN)
        {
            return false;
        }
        self.span = Some(now);
        self.starts[self.oldest] = Some(now);
        self.oldest = (self.oldest + 1) % LATE_LIMIT;
        self.starts[self.oldest].is_some_and(|start| now.saturating_sub(start) < LATE_WINDOW)
    }

    /// A block is late at `now` for a reason that says nothing of the
    /// machine; if it lasts beyond the span, it counts.
    pub(super) fn excuse(&mut self, now: Duration) {
        self.span = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lates `gap` apart, `count` times; the rank of the one that is too much.
    fn stopped_at(gap: Duration, count: u32) -> Option<u32> {
        let mut lateness = Lateness::default();
        (1..=count).find(|rank| lateness.late(gap * *rank))
    }

    /// F126: the last one allowed, then the one too many.
    #[test]
    fn the_tenth_late_span_in_five_seconds_is_too_much() {
        let gap = Duration::from_millis(500);
        assert_eq!(stopped_at(gap, 9), None);
        assert_eq!(stopped_at(gap, 10), Some(10));
    }

    /// F126: as many, over 5 seconds or more, never add up.
    #[test]
    fn late_spans_spread_over_more_than_five_seconds_do_not_add_up() {
        let nine_gaps_last_the_window = LATE_WINDOW.div_f64(9.0) + Duration::from_nanos(9);
        assert_eq!(stopped_at(nine_gaps_last_the_window, 200), None);
        assert_eq!(stopped_at(Duration::from_millis(555), 200), Some(10));
    }

    /// A stall counts once per span, whatever the number of blocks.
    #[test]
    fn a_stall_counts_once_per_span() {
        let block = Duration::from_millis(10);
        // The tenth span starts 45 blocks after the first.
        assert_eq!(stopped_at(block, 45), None);
        assert_eq!(stopped_at(block, 46), Some(46));
    }

    #[test]
    fn an_excused_late_counts_only_if_it_lasts() {
        let mut lateness = Lateness::default();
        for press in 0..50 {
            let now = Duration::from_millis(100) * press;
            lateness.excuse(now);
            assert!(!lateness.late(now + Duration::from_millis(40)), "{press}");
        }
        assert_eq!(lateness.starts, [None; LATE_LIMIT]);
        let mut lateness = Lateness::default();
        lateness.excuse(Duration::ZERO);
        let stopped = (1..100).find(|block| lateness.late(Duration::from_millis(10) * *block));
        assert_eq!(stopped, Some(50));
    }
}

//! Clock common to all the sources of an outgoing video, pure logic: the
//! viewers see one stream, whose instants never go back, whichever source is
//! captured, repeated or replaced (F456).

use std::time::Duration;

/// Smallest gap between two instants given.
pub(super) const STEP: Duration = Duration::from_millis(1);

/// Lag of a source's clock on ours beyond which its next image starts again
/// from ours: a source that stopped its clock, or that went back.
const MAX_DRIFT: Duration = Duration::from_millis(500);

/// Common clock: instants counted from the start of the outgoing video.
#[derive(Debug, Default)]
pub(super) struct StreamClock {
    /// Last instant given.
    last: Duration,
    /// First image of the current source: its own instant, and ours.
    anchor: Option<(Duration, Duration)>,
}

impl StreamClock {
    /// Another source, whose instants have nothing to do with the previous
    /// one's.
    pub(super) fn restart_source(&mut self) {
        self.anchor = None;
    }

    /// Instant of an image captured at `captured` by the source's clock, and
    /// received at `now`, never later than `now`: the first image of a still
    /// window is old when it is shared, those that follow are not. The pace of
    /// the source is kept.
    pub(super) fn capture(&mut self, captured: Duration, now: Duration) -> Duration {
        let (first, start) = *self.anchor.get_or_insert((captured, now));
        let at = captured
            .checked_sub(first)
            .map(|since| start + since)
            .filter(|at| *at <= now && now - *at <= MAX_DRIFT);
        let at = at.unwrap_or_else(|| {
            self.anchor = Some((captured, now));
            now
        });
        self.tick(at)
    }

    /// Next instant to give at `now`, after all the others. Whole
    /// microseconds: the encoders count in units of their own, and must give
    /// it back unchanged.
    pub(super) fn tick(&mut self, now: Duration) -> Duration {
        let at = now.max(self.last + STEP);
        self.last = Duration::from_micros(u64::try_from(at.as_micros()).unwrap_or(u64::MAX));
        self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn the_pace_of_the_source_is_kept_despite_the_jitter() {
        let mut clock = StreamClock::default();
        // The source counts from 7 s, its images arrive 0 to 9 ms late.
        for index in 0..20u64 {
            let late = index * 7 % 10;
            let at = clock.capture(ms(7_000 + index * 33), ms(50 + index * 33 + late));
            assert_eq!(at, ms(50 + index * 33));
        }
    }

    /// F456: replaced after ten minutes by a source that starts from zero,
    /// repeats included, the clock only goes forward.
    #[test]
    fn a_source_replaced_after_ten_minutes_does_not_take_the_clock_back() {
        let mut clock = StreamClock::default();
        let mut last = Duration::ZERO;
        let mut after = |at: Duration, expected: Duration| {
            assert!(at > last, "{at:?} after {last:?}");
            assert_eq!(at, expected);
            last = at;
        };
        for index in 0..=20 * 60 {
            let at = ms(index * 500 + 1);
            after(clock.capture(at, at), at);
        }
        let end = ms(600_001);
        // Repeated at the very instant of the last image.
        after(clock.tick(end), end + STEP);
        clock.restart_source();
        after(clock.capture(Duration::ZERO, end + ms(40)), end + ms(40));
        after(clock.capture(ms(33), end + ms(75)), end + ms(73));
    }

    /// Shared from a preview whose image is 400 ms old: the next ones are not
    /// dated 400 ms ahead, away from the sound.
    #[test]
    fn an_old_first_image_does_not_push_the_next_ones_into_the_future() {
        let mut clock = StreamClock::default();
        assert_eq!(clock.capture(ms(1_000), ms(400)), ms(400));
        for index in 0..10 {
            let now = ms(433 + index * 33);
            assert_eq!(clock.capture(ms(1_433 + index * 33), now), now);
        }
    }

    #[test]
    fn a_source_whose_clock_stops_or_goes_back_follows_ours() {
        let mut clock = StreamClock::default();
        assert_eq!(clock.capture(ms(1_000), ms(10)), ms(10));
        assert_eq!(clock.capture(ms(1_010), ms(5_000)), ms(5_000));
        assert_eq!(clock.capture(ms(3), ms(5_040)), ms(5_040));
        assert_eq!(clock.capture(ms(36), ms(5_073)), ms(5_073));
        // Finer than a microsecond: nothing the encoder could lose.
        let fine = clock.tick(Duration::from_nanos(6_000_000_999));
        assert_eq!(fine, ms(6_000));
    }
}

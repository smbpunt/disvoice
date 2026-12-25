//! When an image was captured (F486), from the date the system gives it: pure
//! computations. An image captured before "Share" must never go out: any doubt
//! gives an earlier instant, never a later one.

use std::time::{Duration, Instant};

/// How much earlier than its date an image may have been captured. A camera on
/// a cable dates it when it arrives, once exposed (up to 66 ms in the dark),
/// compressed and carried. At most, the first image sent is that much later.
const DOUBT: Duration = Duration::from_millis(100);

/// Instant of an image dated `date`, when the same clock says `clock`, both in
/// nanoseconds. `now` must have been read before `clock`: what passes between
/// the two then makes the image older. `None` if it cannot be told: the image
/// is not to be used.
///
/// A date in the future is wrong by at least its advance, which is taken as
/// further doubt.
pub(super) fn captured_at(now: Instant, clock: i128, date: i128) -> Option<Instant> {
    let gap = u64::try_from(clock.abs_diff(date)).ok()?;
    now.checked_sub(Duration::from_nanos(gap))?
        .checked_sub(DOUBT)
}

/// Images of one opening, on the clock of the camera: each dated from the
/// first, and none beyond the rate asked for (a camera may have no slower
/// one).
#[derive(Debug)]
pub(super) struct Film {
    interval: Duration,
    last: Option<Kept>,
}

/// Last image kept.
#[derive(Debug, Clone, Copy)]
struct Kept {
    /// Its date, in nanoseconds.
    date: i128,
    /// Its instant from the first image.
    at: Duration,
}

impl Film {
    /// At most `frame_rate` images per second.
    pub(super) fn new(frame_rate: u32) -> Self {
        Self {
            interval: Duration::from_secs(1) / frame_rate.max(1),
            last: None,
        }
    }

    /// Instant of the image dated `date`, from the first one; `None` for an
    /// image to leave out, too close to the previous one.
    pub(super) fn keep(&mut self, date: i128) -> Option<Duration> {
        let at = match self.last {
            None => Duration::ZERO,
            // A clock that starts again: the pace goes on from there.
            Some(last) if date < last.date => last.at + self.interval,
            Some(last) => {
                let since = u64::try_from(date.abs_diff(last.date)).unwrap_or(u64::MAX);
                let since = Duration::from_nanos(since);
                // A third of tolerance: images do not come at an even pace.
                if since < self.interval * 2 / 3 {
                    return None;
                }
                last.at.saturating_add(since)
            }
        };
        self.last = Some(Kept { date, at });
        Some(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: i128 = 1_000_000;

    /// F486: an image that took 80 ms to arrive was captured 80 ms before its
    /// arrival, minus the doubt, whatever the origin of the clock.
    #[test]
    fn the_age_of_an_image_is_taken_from_the_clock_of_the_camera() {
        let now = Instant::now() + Duration::from_secs(3_600);
        for origin in [0, 5_000 * MS, -7_000 * MS, i128::from(u64::MAX)] {
            let captured = captured_at(now, origin, origin - 80 * MS).unwrap();
            assert_eq!(now - captured, Duration::from_millis(80) + DOUBT);
        }
    }

    /// F486: exposed before the click, dated by its arrival just after it:
    /// still before the click.
    #[test]
    fn an_image_dated_just_after_the_click_does_not_pass_for_a_later_one() {
        let click = Instant::now() + Duration::from_secs(3_600);
        let arrival = click + Duration::from_millis(60);
        // Dated 50 ms after the click, seen 10 ms later.
        assert!(captured_at(arrival, 60 * MS, 50 * MS).unwrap() < click);
        // The next ones go out.
        let later = click + Duration::from_millis(160);
        assert!(captured_at(later, 160 * MS, 150 * MS).unwrap() > click);
    }

    /// F486: never later than the arrival, even with a date in the future.
    #[test]
    fn a_wrong_date_never_makes_an_image_younger() {
        let now = Instant::now() + Duration::from_secs(3_600);
        for date in [-500, -1, 0, 1, 40, 5_000] {
            let captured = captured_at(now, 0, date * MS).unwrap();
            assert!(captured <= now - DOUBT, "{date} ms");
            assert!(now - captured >= Duration::from_millis(date.unsigned_abs() as u64));
        }
        // Not expressible: not used.
        assert_eq!(captured_at(now, i128::MAX, 0), None);
        assert_eq!(captured_at(now, i128::MAX, i128::MIN), None);
    }

    #[test]
    fn images_are_dated_from_the_first_and_kept_at_the_rate_asked() {
        let mut film = Film::new(30);
        // At 60 images per second, one in two.
        let kept: Vec<_> = (0..6)
            .map(|index| film.keep(9_000 * MS + index * 1_000 * MS / 60).is_some())
            .collect();
        assert_eq!(kept, [true, false, true, false, true, false]);

        let mut film = Film::new(30);
        // At 30, all of them, despite 8 ms of jitter.
        for index in 0..20 {
            let jitter = if index % 2 == 0 { 0 } else { 8 };
            let date = (index * 33 + jitter) * MS;
            let expected = Duration::from_millis((index * 33 + jitter) as u64);
            assert_eq!(film.keep(9_000 * MS + date), Some(expected));
        }
        // A clock that starts again changes neither the images nor their pace.
        let last = Duration::from_millis(19 * 33 + 8);
        let next = last + Duration::from_secs(1) / 30;
        assert_eq!(film.keep(5 * MS), Some(next));
        assert_eq!(film.keep(40 * MS), Some(next + Duration::from_millis(35)));
    }
}

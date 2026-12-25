//! When the system says an image was captured (F486), on the clock of
//! `QueryPerformanceCounter`: pure computations, in the 100 ns units of Media
//! Foundation.

/// Origin of the times of the samples, which their source chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    /// The clock of the system.
    System,
    /// The start of the stream, as documented.
    Stream,
}

/// Dates of the images of one opening.
#[derive(Debug)]
pub(super) struct Dates {
    /// Time of the system just before the camera was started.
    started: i64,
    /// Told by the first sample that needs it.
    origin: Option<Origin>,
}

impl Dates {
    /// Images of a camera about to be started, when the system says `now`.
    pub(super) fn from(now: i64) -> Self {
        Self {
            started: now,
            origin: None,
        }
    }

    /// Date of an image, in nanoseconds: the one its driver gave (`driver`),
    /// already on the clock of the system. Without it, the time of the sample
    /// (`time`), counted from the start of the stream: the stream started
    /// after it was asked to, so the date found can only be too early. `clock`
    /// is the time of the system once the image is there.
    pub(super) fn date(&mut self, driver: Option<u64>, time: i64, clock: i64) -> i128 {
        let date = match driver.filter(|date| *date != 0) {
            Some(date) => i128::from(date),
            None => {
                let started = self.started;
                // The one that makes the first image the most recent.
                let gap = |date: i64| clock.abs_diff(date);
                let is_system = gap(time) < gap(started.saturating_add(time));
                let origin = *self.origin.get_or_insert(if is_system {
                    Origin::System
                } else {
                    Origin::Stream
                });
                match origin {
                    Origin::System => i128::from(time),
                    Origin::Stream => i128::from(started) + i128::from(time.max(0)),
                }
            }
        };
        date * 100
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: i64 = 10_000_000;
    const NANOS: i128 = 100;

    /// F486: the driver knows best, and its clock is that of the system.
    #[test]
    fn the_date_of_the_driver_is_kept() {
        let mut dates = Dates::from(500 * SECOND);
        let date = dates.date(Some(502 * SECOND as u64), 7, 503 * SECOND);
        assert_eq!(date, i128::from(502 * SECOND) * NANOS);
    }

    /// F486: without it, never later than the truth: the stream only starts
    /// after it is asked to.
    #[test]
    fn a_time_of_the_stream_counts_from_before_its_start() {
        let mut dates = Dates::from(500 * SECOND);
        assert_eq!(
            dates.date(None, 0, 501 * SECOND),
            i128::from(500 * SECOND) * NANOS
        );
        // Zero is no date.
        let date = dates.date(Some(0), 2 * SECOND, 503 * SECOND);
        assert_eq!(date, i128::from(502 * SECOND) * NANOS);
        // Even once it films for longer than the machine had been running.
        let date = dates.date(None, 600 * SECOND, 1_101 * SECOND);
        assert_eq!(date, i128::from(1_100 * SECOND) * NANOS);
        assert_eq!(
            dates.date(None, -5, 1_102 * SECOND),
            i128::from(500 * SECOND) * NANOS
        );
    }

    /// Some sources date their samples on the clock of the system, the first
    /// one a little before the start if they already filmed.
    #[test]
    fn a_time_already_on_the_clock_of_the_system_is_kept() {
        let mut dates = Dates::from(500 * SECOND);
        for time in [500 * SECOND - 300_000, 501 * SECOND, 9_000 * SECOND] {
            let date = dates.date(None, time, time + 400_000);
            assert_eq!(date, i128::from(time) * NANOS);
        }
    }
}

//! Regular beat of a channel: a frame every 20 ms, each at a time worked out
//! from the start, never from the one before. It does not drift, however late
//! a wake-up is. Pure logic.

use std::time::Duration;

use disvoice_protocol::MUSIC_FRAME_MS;

/// Length of a frame.
pub(super) const FRAME: Duration = Duration::from_millis(MUSIC_FRAME_MS);

/// Samples of a millisecond, at the 48 kHz of the RTP time of Opus.
const SAMPLES: u64 = 48;

/// Beats sent at once after a late wake-up. The older ones are left out: the
/// listeners would only get them too late.
const MOST_LATE: u64 = 5;

/// Beats of a channel, from its first piece to its last. The RTP time is that
/// of the clock, silences included: the music that comes after the last piece
/// goes on in the same track.
#[derive(Debug)]
pub(super) struct Grid {
    origin: Duration,
    /// Number of the next beat.
    next: u64,
}

impl Grid {
    pub(super) fn starting(now: Duration) -> Self {
        Self {
            origin: now,
            next: 0,
        }
    }

    /// Time of the next beat.
    pub(super) fn at(&self) -> Duration {
        self.origin + Duration::from_millis(self.next * MUSIC_FRAME_MS)
    }

    /// RTP time of the next beat.
    pub(super) fn rtp_time(&self) -> u64 {
        let origin = self.origin.as_micros() * u128::from(SAMPLES) / 1_000;
        // Six million years of it.
        u64::try_from(origin).unwrap_or(u64::MAX) + self.next * MUSIC_FRAME_MS * SAMPLES
    }

    /// This beat is over.
    pub(super) fn step(&mut self) {
        self.next += 1;
    }

    /// Beats fully behind this instant.
    fn behind(&self, now: Duration) -> u64 {
        let late = now.saturating_sub(self.at()).as_millis();
        u64::try_from(late).unwrap_or(u64::MAX) / MUSIC_FRAME_MS
    }

    /// Nothing was heard until now: goes to the next beat to come.
    pub(super) fn align(&mut self, now: Duration) {
        self.next += self.behind(now);
        if self.at() < now {
            self.next += 1;
        }
    }

    /// Leaves out the beats that are too late; how many.
    pub(super) fn leave_late(&mut self, now: Duration) -> u64 {
        let left = self.behind(now).saturating_sub(MOST_LATE - 1);
        self.next += left;
        left
    }
}

/// Rank of the frame heard at this position.
pub(super) fn rank_at(position: Duration) -> u32 {
    let rank = position.as_millis() / FRAME.as_millis();
    u32::try_from(rank).unwrap_or(u32::MAX)
}

/// Position of this frame.
pub(super) fn position_of(rank: u32) -> Duration {
    Duration::from_millis(u64::from(rank) * MUSIC_FRAME_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    /// T218: an hour of beats, each looked at up to 19 ms late: not a
    /// millisecond of drift, in time nor in samples.
    #[test]
    fn an_hour_of_late_wake_ups_does_not_drift() {
        let mut grid = Grid::starting(ms(7));
        for beat in 0..3600 * 50 {
            let late = beat * 7 % 20;
            assert_eq!(grid.leave_late(grid.at() + ms(late)), 0);
            assert_eq!(grid.at(), ms(7 + beat * 20));
            assert_eq!(grid.rtp_time(), 7 * 48 + beat * 960);
            grid.step();
        }
    }

    /// The beats of a long wait are left out, but for the last ones; those of
    /// a silence all are.
    #[test]
    fn what_is_too_late_is_left_out() {
        let mut grid = Grid::starting(ms(0));
        assert_eq!(grid.leave_late(ms(99)), 0);
        assert_eq!(grid.leave_late(ms(100)), 1);
        assert_eq!(grid.leave_late(ms(1_000)), 45);
        assert_eq!(grid.at(), ms(920));
        grid.align(ms(3_600_000));
        assert_eq!(grid.at(), ms(3_600_000));
        assert_eq!(grid.rtp_time(), 3_600 * 48_000);
        grid.align(ms(3_600_001));
        assert_eq!(grid.at(), ms(3_600_020));
        // Another music, later in the same track.
        let later = Grid::starting(ms(3_600_030));
        assert!(later.rtp_time() > grid.rtp_time());
    }
}

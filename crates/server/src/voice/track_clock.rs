//! RTP clock of an outgoing track, which goes on when its occupant changes.
//! Each speaker has their own clock; passed on as is, it would step back
//! under the next occupant, and the client would throw their first frame far
//! ahead of the others.

use std::time::{Duration, Instant};

/// Ticks per second of the RTP clock of Opus.
const SAMPLE_RATE: u128 = 48_000;

/// Length of a frame, in ticks: the least between two occupants.
const FRAME_TICKS: u64 = 960;

/// Last frame sent.
#[derive(Debug, Clone, Copy)]
struct Sent {
    time: u64,
    at: Instant,
}

/// From the clock of the current speaker to that of the track.
#[derive(Debug, Clone, Copy)]
enum Offset {
    /// New speaker: known at their first frame.
    Unknown,
    /// Added to the time of their frames.
    Known(u64),
}

/// Clock of a track.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TrackClock {
    offset: Offset,
    last: Option<Sent>,
}

impl TrackClock {
    /// Track that has carried nothing yet.
    pub(crate) fn new() -> Self {
        Self {
            offset: Offset::Unknown,
            last: None,
        }
    }

    /// The next frame comes from another speaker.
    pub(crate) fn change_speaker(&mut self) {
        self.offset = Offset::Unknown;
    }

    /// Time on the track of a frame received at `at`, from its time on the
    /// clock of its speaker.
    pub(crate) fn place(&mut self, time: u64, at: Instant) -> u64 {
        let offset = match (self.offset, self.last) {
            (Offset::Known(offset), _) => offset,
            (Offset::Unknown, None) => 0,
            (Offset::Unknown, Some(last)) => {
                let silence = ticks(at.saturating_duration_since(last.at));
                let next = last.time.wrapping_add(silence.max(FRAME_TICKS));
                next.wrapping_sub(time)
            }
        };
        self.offset = Offset::Known(offset);
        let time = time.wrapping_add(offset);
        self.last = Some(Sent { time, at });
        time
    }
}

fn ticks(duration: Duration) -> u64 {
    let ticks = duration.as_micros() * SAMPLE_RATE / 1_000_000;
    u64::try_from(ticks).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_speaker_keeps_their_clock() {
        let (mut clock, start) = (TrackClock::new(), Instant::now());
        assert_eq!(clock.place(5_000, start), 5_000);
        assert_eq!(clock.place(5_960, start), 5_960);
    }

    #[test]
    fn the_next_speaker_goes_on_from_the_last_frame() {
        let (mut clock, start) = (TrackClock::new(), Instant::now());
        clock.place(1_000_000, start);
        clock.change_speaker();
        let later = start + Duration::from_secs(2);
        assert_eq!(clock.place(0, later), 1_096_000);
        assert_eq!(clock.place(960, later), 1_096_960);
        // From a clock that is ahead, and without silence.
        clock.change_speaker();
        assert_eq!(clock.place(9_000_000, later), 1_097_920);
    }
}

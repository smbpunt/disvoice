//! Position of the moment (F534), from the last clock heard: the server never
//! repeats it while nothing changes.

use std::time::{Duration, Instant};

use disvoice_protocol::{MAX_PLAYBACK_MS, PlaybackDuration, PlaybackPosition, PlaybackState};

use crate::state::playback::HeardClock;

/// Where everybody is at `now`, never past the end once the length is known.
pub(crate) fn position(
    heard: &HeardClock,
    duration: Option<PlaybackDuration>,
    now: Instant,
) -> Duration {
    let start = Duration::from_millis(heard.clock.position_ms.get());
    let position = match heard.clock.state {
        PlaybackState::Playing => {
            let elapsed = now.saturating_duration_since(heard.heard_at);
            start.saturating_add(elapsed.saturating_mul(heard.clock.speed.percent()) / 100)
        }
        PlaybackState::Waiting | PlaybackState::Loading | PlaybackState::Paused => start,
    };
    match duration {
        Some(duration) => position.min(Duration::from_millis(duration.get())),
        None => position,
    }
}

/// Position as it is sent, cut to what the protocol takes; always there, the
/// bound being that of the type.
pub(super) fn sent(position: Duration) -> Option<PlaybackPosition> {
    let ms = u64::try_from(position.as_millis()).unwrap_or(MAX_PLAYBACK_MS);
    PlaybackPosition::new(ms.min(MAX_PLAYBACK_MS)).ok()
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{PlaybackClock, PlaybackSpeed};

    use super::*;

    const START: Duration = Duration::from_secs(60);

    fn after(state: PlaybackState, speed: PlaybackSpeed, elapsed: u64) -> Duration {
        let now = Instant::now();
        let heard = HeardClock {
            clock: PlaybackClock {
                state,
                position_ms: sent(START).unwrap(),
                speed,
            },
            heard_at: now,
        };
        let duration = PlaybackDuration::new(100_000).unwrap();
        position(&heard, Some(duration), now + Duration::from_secs(elapsed))
    }

    /// F534: it advances only while it plays, at the speed of all.
    #[test]
    fn only_a_playing_clock_advances() {
        use PlaybackState::{Loading, Paused, Playing, Waiting};
        for state in [Waiting, Loading, Paused] {
            assert_eq!(after(state, PlaybackSpeed::Double, 30), START, "{state:?}");
        }
        for (speed, seconds) in [
            (PlaybackSpeed::Normal, 68),
            (PlaybackSpeed::Faster, 70),
            (PlaybackSpeed::Fast, 72),
            (PlaybackSpeed::Double, 76),
        ] {
            let there = after(Playing, speed, 8);
            assert_eq!(there, Duration::from_secs(seconds), "{speed:?}");
        }
    }

    #[test]
    fn it_stops_at_the_end() {
        let end = Duration::from_secs(100);
        let there = after(PlaybackState::Playing, PlaybackSpeed::Normal, 500);
        assert_eq!(there, end);
    }

    #[test]
    fn a_position_sent_is_bounded() {
        let far = sent(Duration::MAX).unwrap();
        assert_eq!(far.get(), MAX_PLAYBACK_MS);
        assert_eq!(sent(Duration::from_millis(63_400)).unwrap().get(), 63_400);
    }
}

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

/// Time between two drawings of the position (F528).
const DRAWN_EVERY: Duration = Duration::from_secs(1);

/// Position to draw: it moves once a second, whatever else is drawn meanwhile.
pub(crate) fn drawn(
    heard: &HeardClock,
    duration: Option<PlaybackDuration>,
    now: Instant,
) -> Duration {
    let elapsed = now.saturating_duration_since(heard.heard_at);
    let whole = heard.heard_at + Duration::from_secs(elapsed.as_secs());
    position(heard, duration, whole)
}

/// Time left before the position drawn moves; `None` as long as it does not.
pub(crate) fn moves_in(
    heard: &HeardClock,
    duration: Option<PlaybackDuration>,
    now: Instant,
) -> Option<Duration> {
    let over = duration.is_some_and(|duration| {
        drawn(heard, Some(duration), now) >= Duration::from_millis(duration.get())
    });
    match heard.clock.state {
        PlaybackState::Playing if !over => {
            let elapsed = now.saturating_duration_since(heard.heard_at);
            let part = Duration::from_nanos(elapsed.subsec_nanos().into());
            Some(DRAWN_EVERY.saturating_sub(part))
        }
        PlaybackState::Playing
        | PlaybackState::Waiting
        | PlaybackState::Loading
        | PlaybackState::Paused => None,
    }
}

/// Position as it is sent, cut to what the protocol takes; always there, the
/// bound being that of the type.
pub(crate) fn sent(position: Duration) -> Option<PlaybackPosition> {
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

    /// F528: drawn once a second, at any speed, and never while nothing
    /// moves.
    #[test]
    fn what_is_drawn_moves_once_a_second() {
        let start = Instant::now();
        let heard = |state| HeardClock {
            clock: PlaybackClock {
                state,
                position_ms: sent(START).unwrap(),
                speed: PlaybackSpeed::Fast,
            },
            heard_at: start,
        };
        let playing = heard(PlaybackState::Playing);
        let end = PlaybackDuration::new(63_000).ok();
        let at = |ms| start + Duration::from_millis(ms);
        for (ms, drawn_ms, left) in [(0, 60_000, 1000), (999, 60_000, 1), (1300, 61_500, 700)] {
            assert_eq!(
                drawn(&playing, end, at(ms)),
                Duration::from_millis(drawn_ms)
            );
            assert_eq!(
                moves_in(&playing, end, at(ms)),
                Some(Duration::from_millis(left))
            );
        }
        assert_eq!(moves_in(&playing, end, at(2000)), None, "at the end");
        for state in [
            PlaybackState::Waiting,
            PlaybackState::Loading,
            PlaybackState::Paused,
        ] {
            assert_eq!(moves_in(&heard(state), end, at(300)), None, "{state:?}");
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

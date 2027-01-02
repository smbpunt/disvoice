//! Clock of the entry being played (F534), pure logic: its state, its
//! position and its speed. The position is worked out from the last change,
//! never added up: it does not drift, however long the entry lasts. The time
//! is given by the caller (`crate::clock::Timer`).

use std::time::Duration;

use disvoice_protocol::{
    MAX_PLAYBACK_MS, PlaybackClock, PlaybackPosition, PlaybackSpeed, PlaybackState,
};

/// Clock of an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct EntryClock {
    state: PlaybackState,
    /// Position when the state, the position or the speed last changed.
    position: Duration,
    /// When that was.
    since: Duration,
    /// When it came into its state.
    entered: Duration,
    speed: PlaybackSpeed,
}

impl EntryClock {
    /// At the start of an entry, in this state.
    pub(super) fn starting(state: PlaybackState, now: Duration) -> Self {
        Self {
            state,
            position: Duration::ZERO,
            since: now,
            entered: now,
            speed: PlaybackSpeed::Normal,
        }
    }

    /// What the entry is doing.
    pub(super) fn state(&self) -> PlaybackState {
        self.state
    }

    /// When it came into its state, wherever it went since.
    pub(super) fn entered(&self) -> Duration {
        self.entered
    }

    /// Where the entry is; only `playing` makes it advance.
    pub(super) fn position(&self, now: Duration) -> Duration {
        match self.state {
            PlaybackState::Playing => {
                let elapsed = now.saturating_sub(self.since);
                self.position + elapsed.saturating_mul(self.speed.percent()) / 100
            }
            PlaybackState::Waiting
            | PlaybackState::Loading
            | PlaybackState::Paused
            | PlaybackState::Unknown => self.position,
        }
    }

    /// Passes to this state, where the entry is; `false` if it already was in
    /// it.
    pub(super) fn enter(&mut self, state: PlaybackState, now: Duration) -> bool {
        let changed = self.state != state;
        if changed {
            self.go_to(self.position(now), now);
            self.state = state;
            self.entered = now;
        }
        changed
    }

    /// Goes to this position, in the same state.
    pub(super) fn go_to(&mut self, position: Duration, now: Duration) {
        self.position = position;
        self.since = now;
    }

    /// Goes on at this speed; `false` if it already was the one.
    pub(super) fn set_speed(&mut self, speed: PlaybackSpeed, now: Duration) -> bool {
        let changed = self.speed != speed;
        if changed {
            self.go_to(self.position(now), now);
            self.speed = speed;
        }
        changed
    }

    /// When the entry gets to this position, if nothing changes; `None` while
    /// it does not advance.
    pub(super) fn reaches(&self, position: Duration) -> Option<Duration> {
        match self.state {
            PlaybackState::Playing => {
                let left = position.saturating_sub(self.position);
                Some(self.since + left.saturating_mul(100) / self.speed.percent())
            }
            PlaybackState::Waiting
            | PlaybackState::Loading
            | PlaybackState::Paused
            | PlaybackState::Unknown => None,
        }
    }

    /// The clock as it is sent at `now`.
    pub(super) fn told(&self, now: Duration) -> PlaybackClock {
        PlaybackClock {
            state: self.state,
            position_ms: position_ms(self.position(now)),
            speed: self.speed,
        }
    }
}

/// Position as the protocol carries it, cut to what it takes.
fn position_ms(position: Duration) -> PlaybackPosition {
    let ms = u64::try_from(position.as_millis()).unwrap_or(MAX_PLAYBACK_MS);
    PlaybackPosition::new(ms.min(MAX_PLAYBACK_MS)).expect("cut to the bound of the type")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn playing(speed: PlaybackSpeed) -> EntryClock {
        let mut clock = EntryClock::starting(PlaybackState::Loading, s(5));
        clock.set_speed(speed, s(6));
        assert!(clock.enter(PlaybackState::Playing, s(10)));
        clock
    }

    /// F534: only `playing` advances, at the speed of all, and the end is
    /// where the position says.
    #[test]
    fn only_a_playing_entry_advances() {
        for (speed, after) in [
            (PlaybackSpeed::Normal, 8),
            (PlaybackSpeed::Faster, 10),
            (PlaybackSpeed::Fast, 12),
            (PlaybackSpeed::Double, 16),
        ] {
            let clock = playing(speed);
            assert_eq!(clock.position(s(18)), s(after), "{speed:?}");
            assert_eq!(clock.reaches(s(after)), Some(s(18)), "{speed:?}");
        }
        use PlaybackState::{Loading, Paused, Playing, Waiting};
        for state in [Waiting, Loading, Paused] {
            let mut clock = playing(PlaybackSpeed::Fast);
            assert!(clock.enter(state, s(14)));
            assert_eq!(clock.position(s(9_000)), s(6), "{state:?}");
            assert_eq!(clock.reaches(s(60)), None);
            assert!(!clock.enter(state, s(9_000)));
            // It goes on from there, at the same speed.
            assert!(clock.enter(Playing, s(9_000)));
            assert_eq!(clock.position(s(9_002)), s(9));
        }
    }

    /// F534: twelve hours of play read every 20 ms, then a thousand changes of
    /// speed and pauses: not a millisecond of drift.
    #[test]
    fn the_position_never_drifts() {
        let clock = playing(PlaybackSpeed::Normal);
        let step = Duration::from_millis(20);
        for tick in (0..12 * 3600 * 50).step_by(997) {
            assert_eq!(clock.position(s(10) + step * tick), step * tick);
        }
        let mut clock = playing(PlaybackSpeed::Normal);
        let (mut now, mut expected_ms) = (s(10), 0);
        let odd = Duration::from_millis(333);
        for round in 0..1_000 {
            let speed = PlaybackSpeed::ALL[round % 4];
            clock.set_speed(speed, now);
            now += odd;
            expected_ms += 333 * u128::from(speed.percent());
            clock.enter(PlaybackState::Paused, now);
            now += odd;
            clock.enter(PlaybackState::Playing, now);
        }
        assert_eq!(clock.position(now).as_millis(), expected_ms / 100);
    }

    /// The position goes out as it is when the message leaves, within the
    /// bounds of the protocol.
    #[test]
    fn a_clock_is_told_as_it_is_now() {
        let mut clock = playing(PlaybackSpeed::Double);
        let told = clock.told(Duration::from_millis(11_250));
        assert_eq!(told.position_ms.get(), 2_500);
        assert_eq!(told.state, PlaybackState::Playing);
        assert_eq!(told.speed, PlaybackSpeed::Double);
        clock.go_to(s(100 * 3600), s(12));
        assert_eq!(clock.told(s(12)).position_ms.get(), MAX_PLAYBACK_MS);
    }
}

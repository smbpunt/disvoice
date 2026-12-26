//! Movement of the position from one sample to the next.

use std::time::{Duration, Instant};

use crate::player::{PlayerSample, PlayerState};

/// Beyond this silence, the page says nothing of what happened meanwhile: it
/// is unknown, never a gesture.
const SILENCE: Duration = Duration::from_secs(2);

/// A step back further than this is a jump.
const BACK: f64 = 0.6;

/// So is a step further than the time gone by, by this much. A loading only
/// makes the position late, never early nor back.
const FORWARD: f64 = 0.9;

/// From one sample to the next, in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Step {
    elapsed: f64,
    moved: f64,
    /// Times the normal speed.
    pub(super) speed: f64,
    /// The position advances as it should.
    pub(super) pace: bool,
}

impl Step {
    /// Faster than any playback, or backwards.
    pub(super) fn jumped(&self) -> bool {
        self.moved < -BACK || self.moved > self.speed * self.elapsed + FORWARD
    }
}

/// What was last seen.
#[derive(Debug, Clone, Copy)]
struct Seen {
    at: Instant,
    position: f64,
    sample: PlayerSample,
}

/// The movement so far.
#[derive(Debug, Clone, Default)]
pub(super) struct Motion {
    last: Option<Seen>,
    /// Since when the position has been advancing.
    moving: Option<Instant>,
}

impl Motion {
    /// Follows a sample; `None` for a first one, or after a silence.
    pub(super) fn follow(&mut self, now: Instant, sample: &PlayerSample) -> Option<Step> {
        let seen = Seen {
            at: now,
            position: sample.position.as_secs_f64(),
            sample: *sample,
        };
        let before = self.last.replace(seen);
        let known = before.filter(|before| now.saturating_duration_since(before.at) <= SILENCE);
        let Some(before) = known else {
            self.moving = None;
            return None;
        };
        let elapsed = now.saturating_duration_since(before.at).as_secs_f64();
        let moved = seen.position - before.position;
        let speed = f64::from(sample.speed) / 100.0;
        let expected = speed * elapsed;
        let pace = sample.state == PlayerState::Playing
            && moved > 0.3 * expected
            && moved < expected + 0.4;
        self.moving = pace.then(|| self.moving.unwrap_or(now));
        Some(Step {
            elapsed,
            moved,
            speed,
            pace,
        })
    }

    /// An advertisement is shown: what comes after is not compared with what
    /// came before.
    pub(super) fn forget(&mut self) {
        *self = Self::default();
    }

    /// Seconds the position has been advancing.
    pub(super) fn moving_for(&self, now: Instant) -> f64 {
        let since = self.moving.map(|at| now.saturating_duration_since(at));
        since.unwrap_or_default().as_secs_f64()
    }

    pub(super) fn position(&self) -> Option<f64> {
        self.last.map(|seen| seen.position)
    }

    pub(super) fn state(&self) -> Option<PlayerState> {
        self.last.map(|seen| seen.sample.state)
    }

    pub(super) fn speed(&self) -> Option<u32> {
        self.last.map(|seen| seen.sample.speed)
    }
}

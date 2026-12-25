//! Lead that the speaker needs, judged on its recent calls: the largest one
//! of the last one to two seconds. It rises at once and comes back down by
//! itself, so that a single long call does not delay the voice until the
//! device is reopened.
//!
//! Called from the speaker callback: neither lock nor allocation, and time is
//! counted in frames played, not read from a clock.

/// Sliding maximum of the speaker calls, in frames.
pub(super) struct CallWindow {
    /// Frames played before the current half of the window is closed: one
    /// second.
    half: usize,
    /// Frames played since the current half began.
    elapsed: usize,
    /// Largest call of the current half.
    current: usize,
    /// Largest call of the half before.
    previous: usize,
    stage: Stage,
}

/// How far the device has come since its opening.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Opened,
    Running,
}

impl CallWindow {
    /// Window of a device that has just been opened at `sample_rate` Hz.
    pub(super) fn new(sample_rate: u32) -> Self {
        Self {
            half: sample_rate as usize,
            elapsed: 0,
            current: 0,
            previous: 0,
            stage: Stage::Opened,
        }
    }

    /// Takes a call of `frames` frames into account and returns the largest
    /// recent one.
    ///
    /// The first call says nothing about the next ones: Windows asks there for
    /// its whole buffer. It only counts until the second one, so that a device
    /// whose calls are all that long is not starved in between.
    pub(super) fn record(&mut self, frames: usize) -> usize {
        if self.stage == Stage::Opened {
            self.stage = Stage::Running;
            return frames;
        }
        if self.elapsed >= self.half {
            self.previous = self.current;
            self.current = 0;
            self.elapsed = 0;
        }
        self.current = self.current.max(frames);
        self.elapsed += frames;
        self.current.max(self.previous)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    /// Window already past its first call.
    fn running() -> CallWindow {
        let mut window = CallWindow::new(RATE);
        window.record(480);
        window
    }

    /// Frames of `call` played until the window comes back to it.
    fn played_until_back(window: &mut CallWindow, call: usize) -> usize {
        let mut played = call;
        while window.record(call) > call {
            played += call;
            assert!(played < 10 * RATE as usize, "never comes back");
        }
        played
    }

    #[test]
    fn a_longer_call_counts_at_once() {
        let mut window = running();
        assert_eq!(window.record(480), 480);
        assert_eq!(window.record(1_056), 1_056);
        assert_eq!(window.record(2_000), 2_000);
    }

    /// Wherever the long call falls in the window, it is kept for one to two
    /// seconds, then forgotten.
    #[test]
    fn a_long_call_is_forgotten_after_one_to_two_seconds() {
        for before in [0, 1, 50, 98, 99, 100, 150] {
            let mut window = running();
            for _ in 0..before {
                window.record(480);
            }
            window.record(9_600);
            let played = played_until_back(&mut window, 480);
            let rate = RATE as usize;
            assert!(
                (rate - 9_600..=2 * rate + 480).contains(&played),
                "after {before} calls: {played} frames"
            );
        }
    }

    #[test]
    fn a_giant_first_call_is_forgotten_at_the_second_one() {
        let mut window = CallWindow::new(RATE);
        // Enough lead for a second call as long as the first one.
        assert_eq!(window.record(1_056), 1_056);
        assert_eq!(window.record(480), 480);
        assert_eq!(window.record(480), 480);
    }

    #[test]
    fn long_calls_that_last_are_never_starved() {
        let mut window = CallWindow::new(RATE);
        for _ in 0..1_000 {
            assert_eq!(window.record(4_096), 4_096);
        }
    }

    #[test]
    fn alternating_calls_do_not_make_the_lead_swing() {
        let mut window = running();
        window.record(1_024);
        for _ in 0..500 {
            assert_eq!(window.record(256), 1_024);
            assert_eq!(window.record(1_024), 1_024);
        }
    }

    /// Later than a whole window: the call still counts, then goes away.
    #[test]
    fn a_call_longer_than_the_window_is_forgotten_too() {
        let mut window = running();
        let late = 3 * RATE as usize;
        assert_eq!(window.record(late), late);
        assert_eq!(window.record(480), late);
        let played = played_until_back(&mut window, 480);
        assert!(played <= RATE as usize + 480, "{played} frames");
    }
}

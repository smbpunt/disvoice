//! Rest of the transmit chain while the headset is muted (F21): the microphone
//! goes nowhere, and unlike the other closings (F443) nobody is warned of a
//! lost voice, so echo cancellation and noise reduction would work for nothing.
//!
//! The blocks are still counted, frame numbers included: only the processing
//! is left out. It goes on as long as its result serves: microphone test, level
//! shown, noise reducer being prepared, sound still played.

use super::CapturePipeline;
use crate::audio::BLOCK_SAMPLES;
use crate::audio::level::LevelDisplay;

/// Silence played with the headset muted before the rest, in 10 ms blocks
/// (500 ms): the echo of the last sound ("Headset muted", F137) has come back
/// to the microphone, and a quick reopening finds a chain that never stopped.
const QUIET_BLOCKS: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Working,
    Resting,
}

/// What the rest depends on, besides the microphone gate.
#[derive(Debug)]
pub(super) struct Rest {
    level: LevelDisplay,
    /// Silent blocks played in a row since the microphone became useless.
    quiet: usize,
    state: State,
}

impl Rest {
    /// The level counts as shown until told otherwise.
    pub(super) fn new() -> Self {
        Self {
            level: LevelDisplay::Shown,
            quiet: 0,
            state: State::Working,
        }
    }

    pub(super) fn set_level_display(&mut self, level: LevelDisplay) {
        self.level = level;
    }

    /// The speaker plays this block.
    pub(super) fn played(&mut self, block: &[f32; BLOCK_SAMPLES]) {
        self.quiet = if block.iter().all(|sample| *sample == 0.0) {
            self.quiet.saturating_add(1)
        } else {
            0
        };
    }

    fn allowed(&self) -> bool {
        self.level == LevelDisplay::Hidden && self.quiet >= QUIET_BLOCKS
    }
}

impl CapturePipeline {
    /// Is the next block, played or captured, left out? On leaving the rest,
    /// prepares the stages for the sound that comes.
    pub(super) fn at_rest(&mut self) -> bool {
        if !self.gate.useless() {
            self.rest.quiet = 0;
        }
        let resting = self.rest.allowed() && self.denoise.settled();
        let state = if resting {
            State::Resting
        } else {
            State::Working
        };
        if self.rest.state == State::Resting && state == State::Working {
            self.echo.resume();
            // What it heard before the rest must not come out now.
            self.denoise.forget();
        }
        self.rest.state = state;
        resting
    }
}

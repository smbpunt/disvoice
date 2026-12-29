//! "Standard" reducer and the last blocks heard, so that it can run behind
//! the microphone: held back by [`Standard::lag`] blocks, what it hands back
//! falls at the same instant of the signal as what "Advanced" does.

use std::collections::VecDeque;

use super::{Block, BuildStandard, Denoiser, push_out};
use crate::audio::BLOCK_SAMPLES;

/// Blocks a fresh reducer hears before its first output counts: RNNoise hands
/// back a block complete only once it has heard the previous one and the next.
const PRIMING: usize = 2;

/// Largest lag: beyond the 20 ms that "Advanced" needs.
const MAX_LAG: usize = 4;

/// Last blocks from the microphone, the current one included.
const HISTORY: usize = MAX_LAG + PRIMING + 1;

/// See the module.
pub(super) struct Standard {
    denoiser: Box<dyn Denoiser + Send>,
    build: BuildStandard,
    /// Blocks between what the microphone captures and what it hears.
    lag: usize,
    /// The newest last.
    history: VecDeque<Block>,
}

impl Standard {
    pub(super) fn new(build: BuildStandard) -> Self {
        Self {
            denoiser: build(),
            build,
            lag: 0,
            history: vec![[0.0; BLOCK_SAMPLES]; HISTORY].into(),
        }
    }

    /// The microphone captured this block: to call once per block, whatever
    /// the level.
    pub(super) fn hear(&mut self, block: &Block) {
        self.history.rotate_left(1);
        if let Some(newest) = self.history.back_mut() {
            *newest = *block;
        }
    }

    /// Denoises the block that is due.
    pub(super) fn run(&mut self) -> Block {
        self.hand(self.lag)
    }

    /// Replaces the reducer by a fresh one held back by `lag` blocks, and
    /// denoises the block that is due: the signal it hands back is whole from
    /// there.
    pub(super) fn start_afresh(&mut self, lag: usize) -> Block {
        self.lag = lag.min(MAX_LAG);
        self.denoiser = (self.build)();
        for before in (1..=PRIMING).rev() {
            self.hand(self.lag + before);
        }
        self.run()
    }

    /// Pushes out what the reducer heard.
    pub(super) fn push_out(&mut self) {
        push_out(self.denoiser.as_mut());
    }

    /// Forgets the last blocks: a held back reducer hears silence instead.
    pub(super) fn forget_input(&mut self) {
        for block in &mut self.history {
            block.fill(0.0);
        }
    }

    pub(super) fn lag(&self) -> usize {
        self.lag
    }

    /// Delay added to the signal, in samples at 48 kHz.
    pub(super) fn delay(&self) -> usize {
        self.own_delay() + self.lag * BLOCK_SAMPLES
    }

    /// Delay without the lag.
    pub(super) fn own_delay(&self) -> usize {
        self.denoiser.delay()
    }

    /// Denoises the block captured `age` blocks ago.
    fn hand(&mut self, age: usize) -> Block {
        let mut block = self.history[HISTORY - 1 - age];
        self.denoiser.denoise(&mut block);
        block
    }
}

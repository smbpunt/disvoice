//! Noise reduction (F126): a chosen level ("Disabled",
//! "Standard" and, with the `deepfilter` feature, "Advanced") and
//! reducers behind the [`Denoiser`] trait. It runs in the processing
//! thread, never in the microphone callback: after echo cancellation,
//! before voice detection.
//!
//! Changing level during a call cuts nothing: the "Advanced" reducer
//! is built and runs on a thread of its own (RNNoise filters
//! during its construction, then during 30 ms of priming), and the switch
//! from one reducer to the other is a crossfade over one block of
//! 10 ms, without a jump in the signal. An "Advanced" reducer that is left is
//! returned; the next one starts from a fresh state.
//!
//! "Advanced" delays the signal by 30 ms, RNNoise by 10 ms: a change of level
//! therefore mixes, for 10 ms, two signals offset by 20 ms. On entering
//! "Advanced", the last 20 ms are replayed; on leaving it, they
//! are skipped. Once per change, it is inaudible in speech.
//!
//! While "Advanced" is in service, "Standard" runs along, held back by
//! those 20 ms ([`Standard::lag`]), and its output is dropped. A block that
//! "Advanced" does not hand back in time (see [`advanced`]) is taken from it:
//! the voice goes on, at the same instant of the signal, only less denoised,
//! until "Advanced" follows again. Nothing is skipped, replayed or delayed
//! further, however often that happens. When "Advanced" is given up, "Standard"
//! goes back to its own delay, as in any change of level.
//!
//! The reducers remember what they heard, over several blocks. When the
//! microphone opens, [`NoiseStage::forget`] pushes that memory out, so that
//! nothing captured before comes back (F447); RNNoise taking over from
//! another level starts from a fresh state, as its memory dates from the
//! last time it ran.

#[cfg(feature = "deepfilter")]
pub(crate) mod advanced;
#[cfg(feature = "deepfilter")]
mod deepfilter;
#[cfg(test)]
pub(crate) mod fakes;
#[cfg(feature = "deepfilter")]
mod hosted;
#[cfg(feature = "deepfilter")]
mod lateness;
mod rnnoise;
mod standard;

use super::BLOCK_SAMPLES;
use super::settings::NoiseReduction;
#[cfg(feature = "deepfilter")]
use advanced::Advanced;
#[cfg(feature = "deepfilter")]
pub use deepfilter::{DeepFilter, HostedDeepFilter};
#[cfg(all(test, feature = "deepfilter"))]
pub(crate) use lateness::REPLY_PATIENCE;
use rnnoise::Rnnoise;
use standard::Standard;

/// 10 ms at 48 kHz.
pub(crate) type Block = [f32; BLOCK_SAMPLES];

/// Noise reducer on 10 ms blocks at 48 kHz. Not necessarily
/// `Send`: DeepFilterNet is not and stays on its thread.
pub(crate) trait Denoiser {
    /// Denoises a block in place, without allocating (except DeepFilterNet: libDF
    /// allocates, outside any audio callback).
    fn denoise(&mut self, block: &mut Block);

    /// Delay added to the signal, in samples at 48 kHz.
    fn delay(&self) -> usize;

    /// Why it lets the blocks through untouched, once it no longer works.
    #[cfg(feature = "deepfilter")]
    fn failure(&self) -> Option<&str> {
        None
    }
}

/// Construction of the "Standard" reducer, called when it takes over: fast
/// enough for the processing thread.
pub(crate) type BuildStandard = fn() -> Box<dyn Denoiser + Send>;

/// Blocks passed to a reducer to push out what it remembers: beyond the
/// analysis windows, the pitch history and the lookahead of both.
const FORGET_BLOCKS: usize = 7;

/// Amplitude of those blocks: inaudible (-60 dBFS), but DeepFilterNet skips
/// quieter blocks without updating its memory.
const FORGET_AMPLITUDE: f32 = 1e-3;

/// State of the noise reduction, for the interface (F126).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NoiseStatus {
    /// The chosen level is applied, or being prepared.
    #[default]
    AsChosen,
    /// "Advanced" is chosen but the machine did not keep up: "Standard" is
    /// applied until the next request. Like [`Self::AdvancedFailed`], never
    /// published without the `deepfilter` feature, where "Advanced" does not
    /// exist.
    #[cfg_attr(not(feature = "deepfilter"), allow(dead_code))]
    AdvancedTooSlow,
    /// Same, but it could not start, or broke down.
    #[cfg_attr(not(feature = "deepfilter"), allow(dead_code))]
    AdvancedFailed,
}

impl NoiseStatus {
    /// Level applied when `chosen` is.
    pub(crate) fn applied(self, chosen: NoiseReduction) -> NoiseReduction {
        match (self, chosen) {
            #[cfg(feature = "deepfilter")]
            (Self::AdvancedTooSlow | Self::AdvancedFailed, NoiseReduction::Advanced) => {
                NoiseReduction::Standard
            }
            (Self::AsChosen | Self::AdvancedTooSlow | Self::AdvancedFailed, _) => chosen,
        }
    }
}

/// Noise reduction stage of the transmit chain.
pub(crate) struct NoiseStage {
    /// Chosen level.
    level: NoiseReduction,
    /// Level applied to the last block: "Standard" while "Advanced"
    /// is getting ready, is late or is unavailable.
    active: NoiseReduction,
    standard: Standard,
    #[cfg(feature = "deepfilter")]
    advanced: Advanced,
    /// Step between the last samples of "Advanced" and of "Standard" running
    /// along: faded out if "Standard" stands in for the next block.
    #[cfg(feature = "deepfilter")]
    seam: f32,
}

/// How long the real "Advanced" reducer is awaited for each block. In tests, a
/// loaded machine must not make it late; those of the lates bring their own
/// [`Advanced`] to [`NoiseStage::with`].
#[cfg(all(feature = "deepfilter", not(test)))]
const ADVANCED_PATIENCE: std::time::Duration = lateness::REPLY_PATIENCE;
#[cfg(all(feature = "deepfilter", test))]
const ADVANCED_PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);

impl NoiseStage {
    /// RNNoise stage (and DeepFilterNet with the feature) at the given level.
    pub(crate) fn new(level: NoiseReduction) -> Self {
        Self::with(
            level,
            || Box::new(Rnnoise::new()),
            #[cfg(feature = "deepfilter")]
            deepfilter::advanced(ADVANCED_PATIENCE),
        )
    }

    /// Stage with the given reducers (tests).
    pub(crate) fn with(
        level: NoiseReduction,
        build_standard: BuildStandard,
        #[cfg(feature = "deepfilter")] advanced: Advanced,
    ) -> Self {
        let mut stage = Self {
            level: NoiseReduction::Off,
            active: NoiseReduction::Off,
            standard: Standard::new(build_standard),
            #[cfg(feature = "deepfilter")]
            advanced,
            #[cfg(feature = "deepfilter")]
            seam: 0.0,
        };
        stage.set(level);
        // No crossfade on the first block: we start directly from the
        // applicable level ("Standard" if "Advanced" is not ready yet).
        stage.active = stage.target();
        stage
    }

    /// Changes level; "Advanced" starts being built, without waiting, if it is
    /// not there: chosen again while unavailable, it is tried again.
    pub(crate) fn set(&mut self, level: NoiseReduction) {
        #[cfg(feature = "deepfilter")]
        if level == NoiseReduction::Advanced {
            self.advanced.request();
        }
        self.level = level;
    }

    /// The microphone starts again, or the voice channel changes: an unavailable "Advanced" is tried again.
    pub(crate) fn retry(&mut self) {
        self.set(self.level);
    }

    /// State for the interface.
    pub(crate) fn status(&self) -> NoiseStatus {
        #[cfg(feature = "deepfilter")]
        if self.level == NoiseReduction::Advanced {
            return self.advanced.status();
        }
        NoiseStatus::AsChosen
    }

    /// Denoises a block in place at the chosen level; at the first block of a
    /// new level, crossfade from the old one. Each block goes through
    /// "Advanced" only once.
    pub(crate) fn process(&mut self, block: &mut Block) {
        let input = *block;
        #[cfg(feature = "deepfilter")]
        self.advanced.poll();
        self.standard.hear(&input);
        *block = match self.target() {
            #[cfg(feature = "deepfilter")]
            NoiseReduction::Advanced => self.run_advanced(&input),
            level @ (NoiseReduction::Off | NoiseReduction::Standard) => self.run(level, &input),
        };
        #[cfg(feature = "deepfilter")]
        self.warm_up(&input);
        self.release_unused();
    }

    /// Delay of the level applied to the last block, in samples at 48 kHz.
    pub(crate) fn delay(&self) -> usize {
        match self.active {
            NoiseReduction::Off => 0,
            NoiseReduction::Standard => self.standard.delay(),
            #[cfg(feature = "deepfilter")]
            NoiseReduction::Advanced => self.advanced.delay(),
        }
    }

    /// Pushes out of the reducers everything they have heard so far, without
    /// losing what they learnt about the background noise: nothing of it
    /// comes out with the next blocks.
    pub(crate) fn forget(&mut self) {
        // Neither applied nor running along, it would start afresh anyway.
        if self.active != NoiseReduction::Off {
            self.standard.push_out();
        }
        self.standard.forget_input();
        // Ready, whether it is applied or still being primed. On its own
        // thread, without waiting: the speaker is fed from this one.
        #[cfg(feature = "deepfilter")]
        {
            self.advanced.forget();
            self.seam = 0.0;
        }
    }

    /// Level applied to the last block.
    #[cfg(test)]
    pub(crate) fn applied(&self) -> NoiseReduction {
        self.active
    }

    /// Is the "Advanced" reducer built (tests)?
    #[cfg(all(test, feature = "deepfilter"))]
    pub(crate) fn advanced_ready(&mut self) -> bool {
        self.advanced.poll();
        self.advanced.is_ready()
    }

    /// Level to apply to this block: "Standard" as long as the
    /// "Advanced" reducer is not ready and primed.
    fn target(&self) -> NoiseReduction {
        match self.level {
            NoiseReduction::Off => NoiseReduction::Off,
            NoiseReduction::Standard => NoiseReduction::Standard,
            #[cfg(feature = "deepfilter")]
            NoiseReduction::Advanced => {
                if self.advanced.is_primed() {
                    NoiseReduction::Advanced
                } else {
                    NoiseReduction::Standard
                }
            }
        }
    }

    /// The block at a level that cannot fail, with a crossfade if it, or the
    /// delay of "Standard", has just changed.
    fn run(&mut self, level: NoiseReduction, input: &Block) -> Block {
        let lag = if self.stands_in() {
            self.standard.lag()
        } else {
            0
        };
        let settled =
            level == self.active && (level == NoiseReduction::Off || lag == self.standard.lag());
        let previous = self.run_active(input);
        if settled {
            return previous;
        }
        self.active = level;
        let mut block = *input;
        if level == NoiseReduction::Standard {
            block = self.standard.start_afresh(lag);
        }
        crossfade(&previous, &mut block);
        block
    }

    /// "Standard" covers a late "Advanced" that is still in service.
    fn stands_in(&self) -> bool {
        #[cfg(feature = "deepfilter")]
        if self.level == NoiseReduction::Advanced {
            return self.advanced.is_ready();
        }
        false
    }

    /// The block at the level of the previous one.
    fn run_active(&mut self, input: &Block) -> Block {
        match self.active {
            NoiseReduction::Off => *input,
            NoiseReduction::Standard => self.standard.run(),
            #[cfg(feature = "deepfilter")]
            NoiseReduction::Advanced => self.run_advanced(input),
        }
    }

    /// The block from "Advanced", or from "Standard" if it is late.
    #[cfg(feature = "deepfilter")]
    fn run_advanced(&mut self, input: &Block) -> Block {
        let mut standard = match self.active {
            NoiseReduction::Off => *input,
            NoiseReduction::Standard | NoiseReduction::Advanced => self.standard.run(),
        };
        let Some(mut block) = self.advanced.denoise(input) else {
            if self.active == NoiseReduction::Advanced {
                fade_out(self.seam, &mut standard);
                self.active = NoiseReduction::Standard;
            }
            return standard;
        };
        if self.active != NoiseReduction::Advanced {
            crossfade(&standard, &mut block);
            let ahead = self
                .advanced
                .delay()
                .saturating_sub(self.standard.own_delay());
            let lag = ahead / BLOCK_SAMPLES;
            if lag != self.standard.lag() {
                standard = self.standard.start_afresh(lag);
            }
            self.active = NoiseReduction::Advanced;
        }
        self.seam = block[BLOCK_SAMPLES - 1] - standard[BLOCK_SAMPLES - 1];
        block
    }

    /// "Advanced" reducer ready but not primed: it receives the
    /// block that RNNoise has just processed (its output is discarded), so that
    /// its 30 ms of delay are filled with real signal when it takes
    /// over, at the block after the last priming block.
    #[cfg(feature = "deepfilter")]
    fn warm_up(&mut self, input: &Block) {
        if self.level == NoiseReduction::Advanced && !self.advanced.is_primed() {
            self.advanced.denoise(input);
        }
    }

    /// "Advanced" left (crossfade included): its reducer is returned.
    fn release_unused(&mut self) {
        #[cfg(feature = "deepfilter")]
        if self.level != NoiseReduction::Advanced && self.active != NoiseReduction::Advanced {
            self.advanced.release();
        }
    }
}

/// Passes quiet blocks to a reducer until nothing is left of what it heard.
fn push_out(denoiser: &mut dyn Denoiser) {
    let quiet = std::array::from_fn(|index| {
        // 1.5 kHz triangle, neither silence nor a step.
        let phase = (index % 32) as f32 / 16.0 - 1.0;
        FORGET_AMPLITUDE * (2.0 * phase.abs() - 1.0)
    });
    for _ in 0..FORGET_BLOCKS {
        denoiser.denoise(&mut { quiet });
    }
}

/// Adds to a block a step that fades out linearly: it follows without a jump a
/// signal that ended `step` above it.
#[cfg(feature = "deepfilter")]
fn fade_out(step: f32, block: &mut Block) {
    for (index, sample) in block.iter_mut().enumerate() {
        let weight = 1.0 - (index + 1) as f32 / BLOCK_SAMPLES as f32;
        *sample = (*sample + step * weight).clamp(-1.0, 1.0);
    }
}

/// Crossfade over one block: `previous` fades out while `block`
/// rises, linearly; the last sample is that of `block`.
fn crossfade(previous: &Block, block: &mut Block) {
    for (index, (sample, old)) in block.iter_mut().zip(previous).enumerate() {
        let weight = (index + 1) as f32 / BLOCK_SAMPLES as f32;
        *sample = old * (1.0 - weight) + *sample * weight;
    }
}

#[cfg(test)]
mod tests;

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
//! 10 ms, without a jump in the signal. An "Advanced" reducer that is left is returned;
//! the next one starts from a fresh state.
//!
//! "Advanced" delays the signal by 30 ms, RNNoise by 10 ms: the crossfade
//! therefore mixes, for 10 ms, two signals offset by 20 ms. On entering
//! "Advanced", the last 20 ms are replayed; on leaving it, they
//! are skipped. Aligning the two during the crossfade would be pointless:
//! delaying RNNoise by 20 ms more for the crossfade block alone would create
//! the same jump just before it. The crossfade avoids any popping (no
//! discontinuity); there remains, once per change, 10 ms of blurred signal,
//! inaudible in speech.
//!
//! The reducers remember what they heard, over several blocks. When the
//! microphone opens, [`NoiseStage::forget`] pushes that memory out, so that
//! nothing captured before comes back (F447); RNNoise taking over from
//! another level starts from a fresh state, as its memory dates from the
//! last time it ran.

#[cfg(feature = "deepfilter")]
mod deepfilter;
#[cfg(test)]
pub(crate) mod fakes;
#[cfg(feature = "deepfilter")]
mod hosted;
#[cfg(feature = "deepfilter")]
mod model;
mod rnnoise;

use super::BLOCK_SAMPLES;
use super::settings::NoiseReduction;
#[cfg(feature = "deepfilter")]
pub use deepfilter::{DeepFilter, HostedDeepFilter};
#[cfg(all(test, feature = "deepfilter"))]
pub(crate) use hosted::{Build, REPLY_TIMEOUT};
use rnnoise::Rnnoise;

/// Noise reducer on 10 ms blocks at 48 kHz. Not necessarily
/// `Send`: DeepFilterNet is not and stays on its thread.
pub(crate) trait Denoiser {
    /// Denoises a block in place, without allocating (except DeepFilterNet: libDF
    /// allocates, outside any audio callback).
    fn denoise(&mut self, block: &mut [f32; BLOCK_SAMPLES]);

    /// Delay added to the signal, in samples at 48 kHz.
    fn delay(&self) -> usize;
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
    /// "Advanced" is chosen but unavailable on this machine
    /// (construction failed, reducer too slow or stopped): "Standard"
    /// is applied until the next level choice. Never published without
    /// the `deepfilter` feature, where "Advanced" does not exist.
    #[cfg_attr(not(feature = "deepfilter"), allow(dead_code))]
    AdvancedUnavailable,
}

/// Noise reduction stage of the transmit chain.
pub(crate) struct NoiseStage {
    /// Chosen level.
    level: NoiseReduction,
    /// Level applied to the last block: "Standard" while "Advanced"
    /// is getting ready or if it is unavailable.
    active: NoiseReduction,
    standard: Box<dyn Denoiser + Send>,
    build_standard: BuildStandard,
    #[cfg(feature = "deepfilter")]
    advanced: Advanced,
}

/// "Advanced" reducer and its construction.
#[cfg(feature = "deepfilter")]
struct Advanced {
    build: hosted::Build,
    slot: hosted::Slot,
    /// Maximum wait for a response ([`hosted::REPLY_TIMEOUT`]).
    reply_timeout: std::time::Duration,
    /// Priming blocks already passed to the ready reducer.
    fed: usize,
}

/// "Advanced" priming blocks: its delay (30 ms) in 10 ms blocks.
#[cfg(feature = "deepfilter")]
const WARMUP_BLOCKS: usize = 3;

impl NoiseStage {
    /// RNNoise stage (and DeepFilterNet with the feature) at the given level.
    pub(crate) fn new(level: NoiseReduction) -> Self {
        Self::with(
            level,
            || Box::new(Rnnoise::new()),
            #[cfg(feature = "deepfilter")]
            std::sync::Arc::new(deepfilter::build),
            #[cfg(feature = "deepfilter")]
            hosted::REPLY_TIMEOUT,
        )
    }

    /// Real reducers, "Advanced" being awaited as long as it takes: a loaded
    /// machine must not make it give up (tests).
    #[cfg(test)]
    pub(crate) fn patient(level: NoiseReduction) -> Self {
        Self::with(
            level,
            || Box::new(Rnnoise::new()),
            #[cfg(feature = "deepfilter")]
            std::sync::Arc::new(deepfilter::build),
            #[cfg(feature = "deepfilter")]
            std::time::Duration::from_secs(10),
        )
    }

    /// Stage with the given reducers (tests); "Advanced" is given up if
    /// it does not answer within `reply_timeout`.
    pub(crate) fn with(
        level: NoiseReduction,
        build_standard: BuildStandard,
        #[cfg(feature = "deepfilter")] build: hosted::Build,
        #[cfg(feature = "deepfilter")] reply_timeout: std::time::Duration,
    ) -> Self {
        let mut stage = Self {
            level: NoiseReduction::Off,
            active: NoiseReduction::Off,
            standard: build_standard(),
            build_standard,
            #[cfg(feature = "deepfilter")]
            advanced: Advanced {
                build,
                slot: hosted::Slot::Empty,
                reply_timeout,
                fed: 0,
            },
        };
        stage.set(level);
        // No crossfade on the first block: we start directly from the
        // applicable level ("Standard" if "Advanced" is not ready yet).
        stage.active = stage.target();
        stage
    }

    /// Changes level; a newly chosen "Advanced" starts being
    /// built, without waiting. Unavailable, it is retried only at
    /// a new choice (leaving the level returns the slot).
    pub(crate) fn set(&mut self, level: NoiseReduction) {
        #[cfg(feature = "deepfilter")]
        if level == NoiseReduction::Advanced && self.level != level {
            let advanced = &mut self.advanced;
            advanced
                .slot
                .request(&advanced.build, advanced.reply_timeout);
        }
        self.level = level;
    }

    /// State for the interface.
    pub(crate) fn status(&self) -> NoiseStatus {
        #[cfg(feature = "deepfilter")]
        if self.level == NoiseReduction::Advanced && self.advanced.slot.is_unavailable() {
            return NoiseStatus::AdvancedUnavailable;
        }
        NoiseStatus::AsChosen
    }

    /// Denoises a block in place at the chosen level; at the first block of a
    /// new level, crossfade from the old one. Each block goes through
    /// each reducer only once.
    pub(crate) fn process(&mut self, block: &mut [f32; BLOCK_SAMPLES]) {
        let input = *block;
        #[cfg(feature = "deepfilter")]
        self.advanced.slot.poll();
        let mut target = self.target();
        if target == NoiseReduction::Standard {
            self.refresh_standard();
        }
        if !self.run(target, block) {
            // "Advanced" lost at this block: RNNoise takes it, without a crossfade
            // from a reducer that no longer responds.
            self.refresh_standard();
            self.standard.denoise(block);
            target = NoiseReduction::Standard;
            self.active = target;
        }
        if target != self.active {
            let mut previous = input;
            if self.run(self.active, &mut previous) {
                crossfade(&previous, block);
            }
            self.active = target;
        }
        #[cfg(feature = "deepfilter")]
        self.warm_up(target, &input);
        self.release_unused();
    }

    /// Is the chosen level applied for good? Not while "Advanced" is being
    /// prepared or returned, nor before the crossfade to a new level.
    pub(crate) fn settled(&self) -> bool {
        #[cfg(feature = "deepfilter")]
        {
            let slot = &self.advanced.slot;
            if self.level == NoiseReduction::Advanced && slot.is_unavailable() {
                return self.active == NoiseReduction::Standard;
            }
            if self.level != NoiseReduction::Advanced && !slot.is_empty() {
                return false;
            }
        }
        self.active == self.level
    }

    /// Delay of the level applied to the last block, in samples at 48 kHz.
    pub(crate) fn delay(&self) -> usize {
        match self.active {
            NoiseReduction::Off => 0,
            NoiseReduction::Standard => self.standard.delay(),
            #[cfg(feature = "deepfilter")]
            NoiseReduction::Advanced => self.advanced.slot.delay(),
        }
    }

    /// Pushes out of the reducers everything they have heard so far, without
    /// losing what they learnt about the background noise: nothing of it
    /// comes out with the next blocks.
    pub(crate) fn forget(&mut self) {
        // Not applied, it would start afresh anyway.
        if self.active == NoiseReduction::Standard {
            push_out(self.standard.as_mut());
        }
        // Ready, whether it is applied or still being primed. On its own
        // thread, without waiting: the speaker is fed from this one.
        #[cfg(feature = "deepfilter")]
        self.advanced.slot.forget();
    }

    /// "Standard" about to take over from another level: its memory dates
    /// from the last time it ran, it starts afresh.
    fn refresh_standard(&mut self) {
        if self.active != NoiseReduction::Standard {
            self.standard = (self.build_standard)();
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
        self.advanced.slot.poll();
        self.advanced.slot.is_ready()
    }

    /// Level to apply to this block: "Standard" as long as the
    /// "Advanced" reducer is not ready and primed.
    fn target(&self) -> NoiseReduction {
        match self.level {
            NoiseReduction::Off => NoiseReduction::Off,
            NoiseReduction::Standard => NoiseReduction::Standard,
            #[cfg(feature = "deepfilter")]
            NoiseReduction::Advanced => {
                if self.advanced.slot.is_ready() && self.advanced.fed >= WARMUP_BLOCKS {
                    NoiseReduction::Advanced
                } else {
                    NoiseReduction::Standard
                }
            }
        }
    }

    /// Passes the block to the level's reducer; `false` if "Advanced" did not
    /// process it (reducer lost: block left as is).
    fn run(&mut self, level: NoiseReduction, block: &mut [f32; BLOCK_SAMPLES]) -> bool {
        match level {
            NoiseReduction::Off => true,
            NoiseReduction::Standard => {
                self.standard.denoise(block);
                true
            }
            #[cfg(feature = "deepfilter")]
            NoiseReduction::Advanced => self.advanced.slot.denoise(block),
        }
    }

    /// "Advanced" reducer ready but not yet primed: it receives the
    /// block that RNNoise has just processed (its output is discarded), so that
    /// its 30 ms of delay are filled with real signal when it takes
    /// over, at the block after the last priming block.
    #[cfg(feature = "deepfilter")]
    fn warm_up(&mut self, target: NoiseReduction, input: &[f32; BLOCK_SAMPLES]) {
        let advanced = &mut self.advanced;
        if !advanced.slot.is_ready() {
            advanced.fed = 0;
        } else if self.level == NoiseReduction::Advanced
            && target != NoiseReduction::Advanced
            && advanced.fed < WARMUP_BLOCKS
            && advanced.slot.denoise(&mut input.clone())
        {
            advanced.fed += 1;
        }
    }

    /// "Advanced" left (crossfade included): its reducer is returned.
    fn release_unused(&mut self) {
        #[cfg(feature = "deepfilter")]
        if self.level != NoiseReduction::Advanced && self.active != NoiseReduction::Advanced {
            self.advanced.slot.release();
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

/// Crossfade over one block: `previous` fades out while `block`
/// rises, linearly; the last sample is that of `block`.
fn crossfade(previous: &[f32; BLOCK_SAMPLES], block: &mut [f32; BLOCK_SAMPLES]) {
    for (index, (sample, old)) in block.iter_mut().zip(previous).enumerate() {
        let weight = (index + 1) as f32 / BLOCK_SAMPLES as f32;
        *sample = old * (1.0 - weight) + *sample * weight;
    }
}

#[cfg(test)]
mod tests;

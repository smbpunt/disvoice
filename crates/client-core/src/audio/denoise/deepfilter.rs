//! "Advanced" noise reduction (F126): DeepFilterNet 3 through libDF, model
//! embedded in the binary, inference by `tract` (pure Rust).
//!
//! The model works in steps of 480 samples at 48 kHz, exactly our
//! 10 ms blocks: one block in, one block out, no intermediate buffer.
//! It delays the signal by `fft_size - hop_size + lookahead × hop_size`
//! samples (960 − 480 + 2 × 480 = 1440, i.e. 30 ms).
//!
//! libDF allocates at each block and its state is not `Send`: in the client,
//! this reducer is built, used and released on a thread of its own (see
//! `hosted`), never in an audio callback. Its construction (decompression and
//! optimisation of the model) takes there as long as it needs.

use std::sync::Arc;
use std::time::Duration;

use df::tract::{DfParams, DfTract, RuntimeParams};
use tract_onnx::prelude::tract_ndarray::Array2;

use super::Denoiser;
use super::advanced::Advanced;
use super::hosted::ThreadHost;
use super::lateness::REPLY_PATIENCE;
use crate::audio::{AudioError, BLOCK_SAMPLES, SAMPLE_RATE};

/// DeepFilterNet 3 reducer on 10 ms blocks at 48 kHz.
///
/// Public for the measurement bench (`src/bin/deepfilter_bench.rs`): the
/// client only uses it through the
/// [`NoiseReduction::Advanced`](crate::NoiseReduction::Advanced) level.
pub struct DeepFilter {
    model: DfTract,
    noisy: Array2<f32>,
    enhanced: Array2<f32>,
    /// First libDF error: it is not reported again at each block.
    failure: Option<String>,
}

impl DeepFilter {
    /// Loads the embedded model. Slow (several tens of ms): to
    /// call off the audio path.
    pub fn new() -> Result<Self, AudioError> {
        // DeepFilterNet 3 model embedded (libDF `default-model` feature),
        // one channel, no post-filter, unbounded attenuation.
        let model = DfTract::new(DfParams::default(), &RuntimeParams::default())
            .map_err(AudioError::denoise)?;
        if model.hop_size != BLOCK_SAMPLES || model.sr != SAMPLE_RATE as usize {
            return Err(AudioError::denoise(format!(
                "modèle à {} Hz par pas de {} échantillons, attendu {SAMPLE_RATE} Hz par {BLOCK_SAMPLES}",
                model.sr, model.hop_size
            )));
        }
        Ok(Self {
            model,
            noisy: Array2::zeros((1, BLOCK_SAMPLES)),
            enhanced: Array2::zeros((1, BLOCK_SAMPLES)),
            failure: None,
        })
    }

    /// Delay added to the signal, in samples at 48 kHz: transform window
    /// minus the step, plus the model's lookahead (same formula
    /// as libDF's `deep-filter` binary).
    pub fn latency_samples(&self) -> usize {
        self.model.fft_size - self.model.hop_size + self.model.lookahead * self.model.hop_size
    }

    /// Denoises a 10 ms block in place. If libDF fails, the block passes
    /// as is; the output is always finite and bounded to [-1, 1].
    pub fn process(&mut self, block: &mut [f32; BLOCK_SAMPLES]) {
        for (noisy, sample) in self.noisy.iter_mut().zip(block.iter()) {
            *noisy = model_input(*sample);
        }
        if let Err(error) = self
            .model
            .process(self.noisy.view(), self.enhanced.view_mut())
        {
            if self.failure.is_none() {
                tracing::warn!("\"Advanced\" noise reduction: {error}");
                self.failure = Some(error.to_string());
            }
            return;
        }
        for (sample, enhanced) in block.iter_mut().zip(self.enhanced.iter()) {
            *sample = if enhanced.is_finite() {
                enhanced.clamp(-1.0, 1.0)
            } else {
                0.0
            };
        }
    }
}

/// Largest amplitude given to libDF. It writes a warning
/// ("Possible clipping detected") to the log for each block in which
/// a sample exceeds 0.9999, and the microphone gain clips at 1.0: a
/// saturated microphone would write 100 per second. Bounding to 0.9999 is
/// −0.0009 dB on the already-clipped samples only: inaudible.
const MODEL_INPUT_LIMIT: f32 = 0.9999;

/// Sample given to libDF: finite (a NaN or an infinity would contaminate
/// its states for good: microphone mute until the level changes) and
/// bounded under its clipping threshold.
fn model_input(sample: f32) -> f32 {
    if sample.is_finite() {
        sample.clamp(-MODEL_INPUT_LIMIT, MODEL_INPUT_LIMIT)
    } else {
        0.0
    }
}

/// The reducer on its thread, not asked for yet, each block awaited at most
/// `patience`.
pub(super) fn advanced(patience: Duration) -> Advanced {
    let build = || Ok(Box::new(DeepFilter::new()?) as Box<dyn Denoiser>);
    Advanced::new(Box::new(ThreadHost(Arc::new(build))), patience)
}

/// DeepFilterNet on its thread, exactly as the client uses it
/// (round trip per block, bounded response delay, given up if it no longer
/// keeps up). Public for the measurement bench, which thus quantifies the
/// product's path.
pub struct HostedDeepFilter {
    advanced: Advanced,
}

impl HostedDeepFilter {
    /// Starts the thread and waits for the model construction (slow: not on
    /// an audio path).
    pub fn start() -> Result<Self, AudioError> {
        let mut advanced = advanced(REPLY_PATIENCE);
        advanced.request();
        while !advanced.is_ready() {
            if let Some(cause) = advanced.cause() {
                return Err(AudioError::denoise(cause));
            }
            std::thread::sleep(Duration::from_millis(1));
            advanced.poll();
        }
        Ok(Self { advanced })
    }

    /// Denoises a 10 ms block through the reducer thread; `false` if its
    /// answer is late, the block being then left as is, and an error once the
    /// client would have given the reducer up.
    pub fn process(&mut self, block: &mut [f32; BLOCK_SAMPLES]) -> Result<bool, AudioError> {
        if let Some(denoised) = self.advanced.denoise(block) {
            *block = denoised;
            return Ok(true);
        }
        self.advanced
            .cause()
            .map_or(Ok(false), |cause| Err(AudioError::denoise(cause)))
    }
}

impl Denoiser for DeepFilter {
    fn denoise(&mut self, block: &mut [f32; BLOCK_SAMPLES]) {
        self.process(block);
    }

    fn delay(&self) -> usize {
        self.latency_samples()
    }

    fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_signals::{rms, white_noise};

    fn run(filter: &mut DeepFilter, input: &[f32]) -> Vec<f32> {
        let mut output = Vec::with_capacity(input.len());
        for chunk in input.as_chunks::<BLOCK_SAMPLES>().0 {
            let mut block = *chunk;
            filter.process(&mut block);
            output.extend_from_slice(&block);
        }
        output
    }

    /// F126: "Advanced" lowers a generated noise by more than 10 dB (measured
    /// after one second of warm-up), and delays by 40 ms at most.
    #[test]
    fn advanced_reduces_generated_noise_by_more_than_10_db() {
        let mut filter = DeepFilter::new().expect("embedded model");
        assert!(filter.latency_samples() <= 40 * 48, "latence ≤ 40 ms");
        let noise = white_noise(0.05, 3 * 48_000, 3);
        let output = run(&mut filter, &noise);
        let reduction_db = 20.0 * (rms(&noise[48_000..]) / rms(&output[48_000..])).log10();
        assert!(reduction_db > 10.0, "reduction of {reduction_db} dB");
    }

    /// No invalid sample on digital silence (30 s), nor on the
    /// voice that follows, nor on a saturated signal.
    #[test]
    fn silence_and_overload_give_no_invalid_sample() {
        let mut filter = DeepFilter::new().expect("embedded model");
        let silence = run(&mut filter, &vec![0.0; 30 * 48_000]);
        assert!(silence.iter().all(|sample| sample.is_finite()));
        let loud: Vec<f32> = white_noise(1.0, 48_000, 4)
            .into_iter()
            .map(|sample| sample * 4.0)
            .collect();
        let after = run(&mut filter, &loud);
        assert!(
            after
                .iter()
                .all(|sample| sample.is_finite() && sample.abs() <= 1.0)
        );
    }

    /// A very faint but non-zero noise gives no invalid sample.
    /// libDF returns zeros without calling the model when the mean
    /// square of a block stays under 1e-7 (RMS 3.2e-4): a noise at 1e-5
    /// would never reach the model. Uniform noise at 1e-3 (RMS
    /// 5.8e-4), the faintest that surely goes through the model.
    #[test]
    fn faint_noise_gives_no_invalid_sample() {
        let mut filter = DeepFilter::new().expect("embedded model");
        let faint = white_noise(1e-3, 2 * 48_000, 5);
        assert!(rms(&faint).powi(2) > 1e-7, "must reach the model");
        let output = run(&mut filter, &faint);
        assert!(output.iter().all(|sample| sample.is_finite()));
    }

    /// Signal close to a voice, which the model lets through (a stable
    /// sine or white noise are erased): sawtooth whose
    /// pitch slides between 120 and 180 Hz, in syllables of 250 ms.
    fn voice_like(len: usize) -> Vec<f32> {
        use std::f32::consts::TAU;
        let mut phase = 0.0_f32;
        (0..len)
            .map(|index| {
                let time = index as f32 / SAMPLE_RATE as f32;
                let pitch = 150.0 + 30.0 * (TAU * 1.5 * time).sin();
                phase = (phase + pitch / SAMPLE_RATE as f32).fract();
                let syllable = (TAU * 2.0 * time).sin().abs();
                0.3 * syllable * (2.0 * phase - 1.0)
            })
            .collect()
    }

    /// A block with NaN and infinities does not contaminate libDF: the
    /// normal signal that follows comes out, finite and non-zero, as from a fresh reducer.
    #[test]
    fn an_invalid_block_does_not_mute_the_microphone() {
        let mut filter = DeepFilter::new().expect("embedded model");
        let mut invalid = [0.1; BLOCK_SAMPLES];
        invalid[0] = f32::NAN;
        invalid[1] = f32::INFINITY;
        invalid[2] = f32::NEG_INFINITY;
        filter.process(&mut invalid);
        assert!(invalid.iter().all(|sample| sample.is_finite()));
        let voice = voice_like(48_000);
        let output = run(&mut filter, &voice);
        let clean = run(&mut DeepFilter::new().expect("embedded model"), &voice);
        assert!(output.iter().all(|sample| sample.is_finite()));
        let (after, fresh) = (rms(&output[24_000..]), rms(&clean[24_000..]));
        assert!(
            fresh > 0.0 && after > 0.5 * fresh,
            "sortie {after}, neuf {fresh}"
        );
    }

    /// libDF "clipping" warnings written by this thread (the tests
    /// run in parallel, each on its own thread).
    mod clipping_log {
        use std::cell::Cell;

        thread_local! {
            static WARNINGS: Cell<usize> = const { Cell::new(0) };
        }

        struct Capture;

        impl log::Log for Capture {
            fn enabled(&self, _: &log::Metadata<'_>) -> bool {
                true
            }

            fn log(&self, record: &log::Record<'_>) {
                if record.level() == log::Level::Warn
                    && record.args().to_string().contains("clipping")
                {
                    WARNINGS.with(|count| count.set(count.get() + 1));
                }
            }

            fn flush(&self) {}
        }

        static CAPTURE: Capture = Capture;

        /// Installs the test log (once per process) and returns the
        /// count of this thread.
        pub(super) fn count() -> usize {
            let _ = log::set_logger(&CAPTURE);
            log::set_max_level(log::LevelFilter::Warn);
            WARNINGS.with(Cell::get)
        }
    }

    /// A saturated microphone writes nothing to the log: libDF does warn
    /// for a block that touches 1.0 (checked on the raw model), but
    /// the input that `process` gives it stays under its threshold.
    #[test]
    fn a_saturated_microphone_does_not_flood_the_log() {
        let mut filter = DeepFilter::new().expect("embedded model");
        let before = clipping_log::count();
        filter.noisy.fill(1.0);
        filter
            .model
            .process(filter.noisy.view(), filter.enhanced.view_mut())
            .expect("bloc brut");
        let raw = clipping_log::count() - before;
        assert!(raw >= 1, "libDF did not warn on a saturated block");
        for _ in 0..100 {
            let mut saturated = [1.0; BLOCK_SAMPLES];
            filter.process(&mut saturated);
            let mut negative = [-1.0; BLOCK_SAMPLES];
            filter.process(&mut negative);
        }
        assert_eq!(
            clipping_log::count() - before,
            raw,
            "avertissements par bloc"
        );
    }
}

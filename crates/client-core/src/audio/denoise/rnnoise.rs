//! "Standard" noise reduction (F126): nnnoiseless, Rust port of
//! RNNoise, on 10 ms blocks at 48 kHz.

use nnnoiseless::DenoiseState;

use super::Denoiser;
use crate::audio::BLOCK_SAMPLES;

/// nnnoiseless works on the 16-bit integer scale.
const SCALE: f32 = 32_768.0;

/// Delay of RNNoise, in samples at 48 kHz (10 ms): its transform windows
/// last two blocks and overlap by half, so a block comes out complete one
/// block later.
const DELAY: usize = BLOCK_SAMPLES;

/// RNNoise reducer; its state is allocated once, at construction.
pub(crate) struct Rnnoise {
    state: Box<DenoiseState<'static>>,
    input: [f32; BLOCK_SAMPLES],
}

impl Rnnoise {
    pub(crate) fn new() -> Self {
        Self {
            state: DenoiseState::new(),
            input: [0.0; BLOCK_SAMPLES],
        }
    }
}

impl Denoiser for Rnnoise {
    fn denoise(&mut self, block: &mut [f32; BLOCK_SAMPLES]) {
        for (scaled, sample) in self.input.iter_mut().zip(block.iter()) {
            *scaled = sample * SCALE;
        }
        self.state.process_frame(block, &self.input);
        for sample in block.iter_mut() {
            *sample = (*sample / SCALE).clamp(-1.0, 1.0);
        }
    }

    fn delay(&self) -> usize {
        DELAY
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_signals::{rms, white_noise};

    /// F126: "Standard" lowers a generated noise by more than 10 dB (measured
    /// after half a second of warm-up).
    #[test]
    fn rnnoise_reduces_generated_noise_by_more_than_10_db() {
        let mut rnnoise = Rnnoise::new();
        let noise = white_noise(0.05, 48_000, 3);
        let mut output = Vec::new();
        for chunk in noise.as_chunks::<BLOCK_SAMPLES>().0 {
            let mut block = *chunk;
            rnnoise.denoise(&mut block);
            output.extend_from_slice(&block);
        }
        let reduction_db = 20.0 * (rms(&noise[24_000..]) / rms(&output[24_000..])).log10();
        assert!(reduction_db > 10.0, "reduction of {reduction_db} dB");
    }
}

//! Réduction de bruit « Standard » (F126) : nnnoiseless, portage Rust de
//! RNNoise, sur des blocs de 10 ms à 48 kHz.

use nnnoiseless::DenoiseState;

use super::Denoiser;
use crate::audio::BLOCK_SAMPLES;

/// nnnoiseless travaille sur l'échelle des entiers 16 bits.
const SCALE: f32 = 32_768.0;

/// Réducteur RNNoise ; son état est alloué une fois, à la construction.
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_signals::{rms, white_noise};

    /// F126 : « Standard » baisse un bruit généré de plus de 10 dB (mesuré
    /// après une demi-seconde de mise en route).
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
        assert!(reduction_db > 10.0, "réduction de {reduction_db} dB");
    }
}

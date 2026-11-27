//! Réduction de bruit (F23) par nnnoiseless (portage Rust de RNNoise), sur
//! des blocs de 10 ms à 48 kHz. Débrayable.

use nnnoiseless::DenoiseState;

use super::BLOCK_SAMPLES;
use super::settings::Toggle;

/// nnnoiseless travaille sur l'échelle des entiers 16 bits.
const SCALE: f32 = 32_768.0;

/// Étage de réduction de bruit.
pub(crate) struct NoiseSuppressor {
    state: Box<DenoiseState<'static>>,
    toggle: Toggle,
    input: [f32; BLOCK_SAMPLES],
}

impl NoiseSuppressor {
    pub(crate) fn new(toggle: Toggle) -> Self {
        Self {
            state: DenoiseState::new(),
            toggle,
            input: [0.0; BLOCK_SAMPLES],
        }
    }

    pub(crate) fn set(&mut self, toggle: Toggle) {
        self.toggle = toggle;
    }

    /// Débruite un bloc de 10 ms en place ; ne fait rien si l'étage est
    /// désactivé.
    pub(crate) fn process(&mut self, block: &mut [f32; BLOCK_SAMPLES]) {
        match self.toggle {
            Toggle::Off => {}
            Toggle::On => {
                for (scaled, sample) in self.input.iter_mut().zip(block.iter()) {
                    *scaled = sample * SCALE;
                }
                self.state.process_frame(block, &self.input);
                for sample in block.iter_mut() {
                    *sample = (*sample / SCALE).clamp(-1.0, 1.0);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_signals::{rms, white_noise};

    /// Valeur efficace en sortie d'une seconde de bruit, après une demi-
    /// seconde de mise en route.
    fn output_rms(toggle: Toggle) -> (f32, f32) {
        let mut suppressor = NoiseSuppressor::new(toggle);
        let noise = white_noise(0.05, 48_000, 3);
        let mut output = Vec::new();
        for chunk in noise.as_chunks::<BLOCK_SAMPLES>().0 {
            let mut block = *chunk;
            suppressor.process(&mut block);
            output.extend_from_slice(&block);
        }
        (rms(&noise[24_000..]), rms(&output[24_000..]))
    }

    #[test]
    fn noise_is_reduced_when_enabled() {
        let (input, output) = output_rms(Toggle::On);
        let reduction_db = 20.0 * (input / output).log10();
        assert!(reduction_db > 10.0, "réduction de {reduction_db} dB");
    }

    #[test]
    fn the_stage_can_be_bypassed() {
        let (input, output) = output_rms(Toggle::Off);
        assert_eq!(input, output);
    }
}

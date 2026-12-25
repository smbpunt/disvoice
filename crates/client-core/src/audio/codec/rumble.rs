//! Filter that takes the hum and the thumps out of the voice. Opus applies it
//! itself in `Voip` but not in `LowDelay`: without this copy, a microphone whose
//! echo cancellation is off (it filters too) would let them through as soon as
//! the channel reaches 96 kbit/s.

use std::f32::consts::PI;

use crate::audio::{FRAME_SAMPLES, SAMPLE_RATE};

/// Cutoff frequency, in Hz: the one of Opus for CELT.
const CUTOFF: f32 = 60.0;

/// Second-order high-pass filter (`hp_cutoff` of libopus).
#[derive(Debug, Default)]
pub(super) struct RumbleFilter {
    memory: [f32; 2],
}

impl RumbleFilter {
    /// Filters a frame that follows the previous one.
    pub(super) fn apply(&mut self, frame: &[f32; FRAME_SAMPLES]) -> [f32; FRAME_SAMPLES] {
        let angle = 1.5 * PI * CUTOFF / SAMPLE_RATE as f32;
        let gain = 1.0 - 0.92 * angle;
        let feedback = [gain * (angle * angle - 2.0), gain * gain];
        frame.map(|input| {
            let output = gain * input + self.memory[0];
            self.memory[0] = self.memory[1] - 2.0 * gain * input - feedback[0] * output;
            self.memory[1] = gain * input - feedback[1] * output;
            output
        })
    }
}

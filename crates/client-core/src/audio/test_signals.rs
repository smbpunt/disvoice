//! Signals generated for the tests (sine, white noise), without a sound card.

use std::f32::consts::TAU;

use super::SAMPLE_RATE;

/// Sine of `frequency` Hz at 48 kHz.
pub(crate) fn sine(frequency: f32, amplitude: f32, len: usize) -> Vec<f32> {
    sine_at(frequency, amplitude, len, SAMPLE_RATE)
}

/// Sine of `frequency` Hz at `rate` Hz.
pub(crate) fn sine_at(frequency: f32, amplitude: f32, len: usize, rate: u32) -> Vec<f32> {
    (0..len)
        .map(|index| amplitude * (TAU * frequency * index as f32 / rate as f32).sin())
        .collect()
}

/// Uniform white noise in [-amplitude, amplitude], reproducible.
pub(crate) fn white_noise(amplitude: f32, len: usize, seed: u64) -> Vec<f32> {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let unit = (state >> 40) as f32 / (1u64 << 24) as f32;
            amplitude * (2.0 * unit - 1.0)
        })
        .collect()
}

/// Valeur efficace.
pub(crate) fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len() as f32).sqrt()
}

/// Number of rising zero crossings, to estimate a frequency.
pub(crate) fn rising_zero_crossings(samples: &[f32]) -> usize {
    samples
        .windows(2)
        .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
        .count()
}

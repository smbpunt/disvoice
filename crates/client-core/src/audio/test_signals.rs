//! Signaux générés pour les tests (sinus, bruit blanc), sans carte son.

use std::f32::consts::TAU;

use super::SAMPLE_RATE;

/// Sinus de `frequency` Hz à 48 kHz.
pub(crate) fn sine(frequency: f32, amplitude: f32, len: usize) -> Vec<f32> {
    sine_at(frequency, amplitude, len, SAMPLE_RATE)
}

/// Sinus de `frequency` Hz à `rate` Hz.
pub(crate) fn sine_at(frequency: f32, amplitude: f32, len: usize, rate: u32) -> Vec<f32> {
    (0..len)
        .map(|index| amplitude * (TAU * frequency * index as f32 / rate as f32).sin())
        .collect()
}

/// Bruit blanc uniforme dans [-amplitude, amplitude], reproductible.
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

/// Nombre de passages par zéro montants, pour estimer une fréquence.
pub(crate) fn rising_zero_crossings(samples: &[f32]) -> usize {
    samples
        .windows(2)
        .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
        .count()
}

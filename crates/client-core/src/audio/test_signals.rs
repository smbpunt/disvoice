//! Signals generated for the tests (sine, white noise), without a sound card.

use std::f32::consts::TAU;
#[cfg(feature = "share")]
use std::sync::Arc;

use super::SAMPLE_RATE;
#[cfg(feature = "share")]
use super::{
    FRAME_SAMPLES,
    codec::{STEREO_FRAME_SAMPLES, ShareAudioEncoder},
};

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

/// Two ears encoded in stereo Opus, by frames of 20 ms, as a share or the music
/// is.
#[cfg(feature = "share")]
pub(crate) fn stereo_packets(left: &[f32], right: &[f32]) -> Vec<Arc<[u8]>> {
    let mut encoder = ShareAudioEncoder::new().unwrap();
    let frames = left.as_chunks::<FRAME_SAMPLES>().0.iter();
    frames
        .zip(right.as_chunks::<FRAME_SAMPLES>().0)
        .map(|(left, right)| {
            let mut stereo = [0.0; STEREO_FRAME_SAMPLES];
            let pairs = stereo.as_chunks_mut::<2>().0.iter_mut();
            for ((pair, left), right) in pairs.zip(left).zip(right) {
                *pair = [*left, *right];
            }
            Arc::from(encoder.encode(&stereo).unwrap())
        })
        .collect()
}

/// Vowel close enough to a voice for noise reduction to let it through (it
/// erases a stable sine): a buzz whose pitch glides around `pitch` Hz,
/// shaped by the resonances `formants`, in syllables of 250 ms. The first
/// one starts at its loudest.
pub(crate) fn vowel(pitch: f32, formants: [f32; 3], len: usize) -> Vec<f32> {
    let rate = SAMPLE_RATE as f32;
    let mut phase = 0.0_f32;
    let mut resonances = [[0.0_f32; 2]; 3];
    let breath = white_noise(0.02, len, 11);
    let mut voice: Vec<f32> = (0..len)
        .map(|index| {
            let time = index as f32 / rate;
            let glide = 0.15 * (TAU * 1.3 * time).sin() + 0.02 * (TAU * 5.5 * time).sin();
            phase = (phase + pitch * (1.0 + glide) / rate).fract();
            // Glottal pulse: opens slowly, closes at once.
            let pulse = if phase < 0.6 { phase / 0.6 } else { 0.0 };
            let source = pulse - 0.3 + breath[index];
            let sum: f32 = formants
                .iter()
                .zip(&mut resonances)
                .zip([1.0, 0.6, 0.3])
                .map(|((frequency, state), gain)| gain * resonate(state, *frequency, source))
                .sum();
            sum * (0.1 + 0.9 * (TAU * 2.0 * time).cos().abs())
        })
        .collect();
    let level = 0.15 / rms(&voice);
    voice.iter_mut().for_each(|sample| *sample *= level);
    voice
}

/// Two-pole resonance at `frequency`, 90 Hz wide.
fn resonate(state: &mut [f32; 2], frequency: f32, input: f32) -> f32 {
    let rate = SAMPLE_RATE as f32;
    let radius = (-std::f32::consts::PI * 90.0 / rate).exp();
    let turn = 2.0 * radius * (TAU * frequency / rate).cos();
    let output = (1.0 - radius) * input + turn * state[0] - radius * radius * state[1];
    *state = [output, state[0]];
    output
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

/// Amplitude of the sine of `frequency` Hz within `samples`, at 48 kHz.
pub(crate) fn amplitude_at(samples: &[f32], frequency: f32) -> f32 {
    let step = TAU * frequency / SAMPLE_RATE as f32;
    let parts = samples.iter().enumerate().map(|(index, sample)| {
        let (sin, cos) = (step * index as f32).sin_cos();
        (sample * sin, sample * cos)
    });
    let (sin, cos) = parts.fold((0.0, 0.0), |sum, part| (sum.0 + part.0, sum.1 + part.1));
    2.0 * f32::hypot(sin, cos) / samples.len().max(1) as f32
}

/// Is this level the one expected, within `margin` of it? Where silence is
/// expected, within `margin` of `full`, the level of what must not be heard.
/// Never a fixed gap: a sound as low as the music would pass for silence.
pub(crate) fn near(found: f32, expected: f32, full: f32, margin: f32) -> bool {
    let scale = if expected == 0.0 { full } else { expected };
    (found - expected).abs() <= margin * scale
}

/// Number of rising zero crossings, to estimate a frequency.
pub(crate) fn rising_zero_crossings(samples: &[f32]) -> usize {
    samples
        .windows(2)
        .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
        .count()
}

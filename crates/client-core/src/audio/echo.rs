//! Echo cancellation (F23) by WebRTC's audio processing module
//! (AEC3, `webrtc-audio-processing` crate, built from source). The
//! played signal serves as a reference to remove its echo from the microphone. Can be switched off.

use webrtc_audio_processing::Processor;
use webrtc_audio_processing::config::{Config, EchoCanceller as Aec3, HighPassFilter};

use super::settings::Toggle;
use super::{AudioError, BLOCK_SAMPLES, SAMPLE_RATE};

/// Delay of the enabled stage, in samples at 48 kHz (9 ms): the band-split
/// filters of the processing module and its overlapping transform. Measured
/// by a test, as the module does not give it. That is the delay once a
/// reference has been played, always the case in the client; before, the
/// module skips the transform and delays by 238 samples only.
pub(crate) const DELAY: usize = 430;

/// Echo cancellation stage, on mono 10 ms blocks at 48 kHz.
pub(crate) struct EchoCanceller {
    processor: Processor,
    toggle: Toggle,
}

impl EchoCanceller {
    pub(crate) fn new(toggle: Toggle) -> Result<Self, AudioError> {
        let processor = Processor::new(SAMPLE_RATE).map_err(AudioError::echo)?;
        let mut canceller = Self { processor, toggle };
        canceller.set(toggle);
        Ok(canceller)
    }

    /// Enables or disables the cancellation; re-enabling it starts from a
    /// fresh state.
    pub(crate) fn set(&mut self, toggle: Toggle) {
        let config = match toggle {
            Toggle::On => Config {
                echo_canceller: Some(Aec3::default()),
                high_pass_filter: Some(HighPassFilter::default()),
                ..Config::default()
            },
            Toggle::Off => Config::default(),
        };
        if toggle != self.toggle {
            self.processor.reinitialize();
        }
        self.processor.set_config(config);
        self.toggle = toggle;
    }

    /// Delay added to the microphone, in samples at 48 kHz.
    pub(crate) fn delay(&self) -> usize {
        match self.toggle {
            Toggle::On => DELAY,
            Toggle::Off => 0,
        }
    }

    /// Played signal (echo reference), 10 ms block.
    pub(crate) fn render(&mut self, block: &[f32; BLOCK_SAMPLES]) {
        if self.toggle == Toggle::Off {
            return;
        }
        if let Err(error) = self.processor.analyze_render_frame([&block[..]]) {
            tracing::debug!("echo cancellation, reference: {error}");
        }
    }

    /// Removes the echo from a 10 ms microphone block, in place.
    pub(crate) fn capture(&mut self, block: &mut [f32; BLOCK_SAMPLES]) {
        if self.toggle == Toggle::Off {
            return;
        }
        if let Err(error) = self.processor.process_capture_frame([&mut block[..]]) {
            tracing::debug!("echo cancellation, microphone: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_signals::{rms, white_noise};

    /// Simulates a speaker heard by the microphone: the microphone picks up the
    /// reference attenuated and delayed by 30 ms. Returns the RMS value of the
    /// microphone before and after the stage, over the last second (out of four).
    fn echo_rms(toggle: Toggle) -> (f32, f32) {
        let mut canceller = EchoCanceller::new(toggle).unwrap();
        let reference = white_noise(0.3, 4 * 48_000, 5);
        let delay = 30 * 48;
        let microphone: Vec<f32> = (0..reference.len())
            .map(|index| index.checked_sub(delay).map_or(0.0, |i| reference[i] * 0.5))
            .collect();
        let mut output = Vec::new();
        for (played, heard) in reference
            .as_chunks::<BLOCK_SAMPLES>()
            .0
            .iter()
            .zip(microphone.as_chunks::<BLOCK_SAMPLES>().0)
        {
            canceller.render(played);
            let mut capture = *heard;
            canceller.capture(&mut capture);
            output.extend_from_slice(&capture);
        }
        let tail = 3 * 48_000;
        (rms(&microphone[tail..]), rms(&output[tail..]))
    }

    /// The bound is just under what the module removes without any NEON code
    /// (27.2 dB): a faster build must not cancel less.
    #[test]
    fn echo_of_the_reference_is_removed() {
        let (before, after) = echo_rms(Toggle::On);
        let reduction_db = 20.0 * (before / after).log10();
        assert!(reduction_db > 26.0, "reduction of {reduction_db} dB");
    }

    /// F447: the delay given is the one measured, wherever the sound falls in
    /// the block.
    #[test]
    fn the_delay_of_the_stage_is_the_measured_one() {
        for toggle in [Toggle::On, Toggle::Off] {
            for offset in [0, 100, 333, 479] {
                let mut canceller = EchoCanceller::new(toggle).unwrap();
                let at = 50 * BLOCK_SAMPLES + offset;
                let mut signal = vec![0.0f32; 60 * BLOCK_SAMPLES];
                signal[at] = 0.5;
                for block in signal.as_chunks_mut::<BLOCK_SAMPLES>().0 {
                    canceller.render(&[0.0; BLOCK_SAMPLES]);
                    canceller.capture(block);
                }
                let peak = (0..signal.len())
                    .max_by(|a, b| signal[*a].abs().total_cmp(&signal[*b].abs()))
                    .unwrap();
                assert_eq!(peak - at, canceller.delay(), "{toggle:?} +{offset}");
            }
        }
    }

    #[test]
    fn the_stage_can_be_bypassed() {
        let (before, after) = echo_rms(Toggle::Off);
        assert_eq!(before, after);
    }
}

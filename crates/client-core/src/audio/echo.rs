//! Echo cancellation (F23) by WebRTC's audio processing module
//! (AEC3, `webrtc-audio-processing` crate, built from source). The
//! played signal serves as a reference to remove its echo from the microphone. Can be switched off.

use webrtc_audio_processing::Processor;
use webrtc_audio_processing::config::{Config, EchoCanceller as Aec3, HighPassFilter};

use super::settings::Toggle;
use super::{AudioError, BLOCK_SAMPLES, SAMPLE_RATE};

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

    #[test]
    fn echo_of_the_reference_is_removed() {
        let (before, after) = echo_rms(Toggle::On);
        let reduction_db = 20.0 * (before / after).log10();
        assert!(reduction_db > 15.0, "reduction of {reduction_db} dB");
    }

    #[test]
    fn the_stage_can_be_bypassed() {
        let (before, after) = echo_rms(Toggle::Off);
        assert_eq!(before, after);
    }
}

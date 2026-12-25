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

/// Most blocks by which the speaker and the microphone get ahead of each other
/// between two steps: the speaker is fed by frames of two blocks, the
/// microphone read by calls of about one.
const MAX_LEAD_CHANGE: usize = 3;

/// Blocks left out while the chain rests.
#[derive(Debug, Default)]
struct Skipped {
    played: usize,
    captured: usize,
}

/// Echo cancellation stage, on mono 10 ms blocks at 48 kHz.
pub(crate) struct EchoCanceller {
    processor: Processor,
    toggle: Toggle,
    skipped: Skipped,
}

impl EchoCanceller {
    pub(crate) fn new(toggle: Toggle) -> Result<Self, AudioError> {
        let processor = Processor::new(SAMPLE_RATE).map_err(AudioError::echo)?;
        let mut canceller = Self {
            processor,
            toggle,
            skipped: Skipped::default(),
        };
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

    /// Leaves out a played block, silent: the chain rests.
    pub(crate) fn skip_render(&mut self) {
        self.skipped.played += 1;
    }

    /// Leaves out a microphone block: the chain rests.
    pub(crate) fn skip_capture(&mut self) {
        self.skipped.captured += 1;
    }

    /// Resumes after a rest, with what the stage learnt of the echo before it.
    /// That holds only if the microphone is still as far behind the speaker,
    /// in blocks: silence makes up for the few that one side is ahead of the
    /// other. A larger difference comes from the devices, whose clocks drift
    /// apart or one of which stopped: the echo takes the same time as before,
    /// nothing is to be made up. One more block each way pushes out the sound
    /// held back since before the rest ([`DELAY`]).
    pub(crate) fn resume(&mut self) {
        let Skipped { played, captured } = std::mem::take(&mut self.skipped);
        let missing = |ahead: usize, behind: usize| match ahead.saturating_sub(behind) {
            few @ ..=MAX_LEAD_CHANGE => few,
            _ => 0,
        };
        for _ in 0..=missing(played, captured) {
            self.render(&[0.0; BLOCK_SAMPLES]);
        }
        for _ in 0..=missing(captured, played) {
            self.capture(&mut [0.0; BLOCK_SAMPLES]);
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

    /// Echo left, in dB under the echo itself, over the first 500 ms played
    /// after 4 s of sound then 3 s of silence. The microphone runs behind the
    /// speaker by `lead` blocks, `lead_after` once the silence is over. During
    /// the rest, the speaker's clock gains `drift` blocks on the microphone's.
    fn echo_after_a_silence(rest: bool, (lead, lead_after): (usize, usize), drift: usize) -> f32 {
        let mut canceller = EchoCanceller::new(Toggle::On).unwrap();
        let (sound, silence) = (400, 300);
        let mut played = white_noise(0.3, (sound + silence + 60) * BLOCK_SAMPLES, 5);
        played[sound * BLOCK_SAMPLES..(sound + silence) * BLOCK_SAMPLES].fill(0.0);
        let delay = 30 * 48;
        let heard: Vec<f32> = (0..played.len())
            .map(|index| index.checked_sub(delay).map_or(0.0, |i| played[i] * 0.5))
            .collect();
        let played = played.as_chunks::<BLOCK_SAMPLES>().0;
        let heard = heard.as_chunks::<BLOCK_SAMPLES>().0;
        // The rest starts and ends within the silence.
        let resting = |block: usize| rest && (sound + 50..sound + silence - 10).contains(&block);
        let mut output = Vec::new();
        let mut rendered = 0;
        for (index, block) in heard.iter().enumerate() {
            let ahead = if index < sound + 100 {
                lead
            } else {
                lead_after
            };
            while rendered < (index + ahead).min(played.len()) {
                // Both ways rest at the same instant, not at the same block.
                if resting(index) {
                    canceller.skip_render();
                } else {
                    canceller.render(&played[rendered]);
                }
                rendered += 1;
            }
            let mut block = *block;
            if resting(index) {
                canceller.skip_capture();
            } else {
                if rest && index == sound + silence - 10 {
                    (0..drift).for_each(|_| canceller.skip_render());
                    canceller.resume();
                }
                canceller.capture(&mut block);
            }
            output.extend_from_slice(&block);
        }
        let first = (sound + silence) * BLOCK_SAMPLES;
        let after = first..first + 24_000;
        let echo = rms(&heard.as_flattened()[after.clone()]);
        20.0 * (echo / rms(&output[after])).log10()
    }

    /// What was learnt of the echo still serves after a rest, even if one side
    /// got ahead of the other, or if the devices drifted for a long time.
    #[test]
    fn the_echo_is_removed_as_well_just_after_a_rest() {
        for (leads, drift) in [((2, 2), 0), ((2, 5), 0), ((5, 2), 0), ((2, 2), 9)] {
            let rested = echo_after_a_silence(true, leads, drift);
            let worked = echo_after_a_silence(false, leads, 0);
            println!("{leads:?}, drift {drift}: {rested} dB after a rest, {worked} without");
            // Beyond 60 dB, nothing is left to hear.
            assert!(rested > worked.min(60.0), "{rested} dB instead of {worked}");
        }
    }
}

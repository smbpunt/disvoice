//! "Test my microphone" (F127), pure type: we record up to
//! 20 seconds of the voice as it would go out (after gain, echo
//! cancellation and the chosen noise reduction), stop whenever we want, then
//! it is replayed locally. Nothing is sent: the microphone gate stays
//! closed for the whole test.
//!
//! The 20 s buffer is reserved all at once at the start of the recording,
//! on the processing thread: no reallocation afterwards, and nothing in
//! the real-time callbacks.

use super::SAMPLE_RATE;

/// Maximum duration of a recording, in seconds.
pub(crate) const MAX_TEST_SECONDS: usize = 20;

/// Samples of a 20 s recording.
const MAX_TEST_SAMPLES: usize = MAX_TEST_SECONDS * SAMPLE_RATE as usize;

/// Microphone test step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MicTestPhase {
    /// Pas de test.
    #[default]
    Idle,
    /// Recording, 20 s at most.
    Recording,
    /// Playback of the recording.
    Playing,
}

/// User action on the test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MicTestAction {
    /// Commence un enregistrement (en abandonnant un test en cours).
    Start,
    /// Stops the recording, which is then replayed, or the playback.
    Stop,
    /// Abandons the test, without playback (settings left).
    Cancel,
}

/// Microphone test.
#[derive(Debug, Default)]
pub(crate) struct MicTest {
    phase: MicTestPhase,
    recording: Vec<f32>,
    /// Next sample replayed.
    position: usize,
}

impl MicTest {
    pub(crate) fn phase(&self) -> MicTestPhase {
        self.phase
    }

    pub(crate) fn apply(&mut self, action: MicTestAction) {
        match action {
            MicTestAction::Start => self.start(),
            MicTestAction::Stop => self.stop(),
            MicTestAction::Cancel => self.finish(),
        }
    }

    fn start(&mut self) {
        self.recording.clear();
        self.recording.reserve_exact(MAX_TEST_SAMPLES);
        self.position = 0;
        self.phase = MicTestPhase::Recording;
    }

    fn stop(&mut self) {
        match self.phase {
            MicTestPhase::Recording if !self.recording.is_empty() => self.play(),
            MicTestPhase::Recording | MicTestPhase::Playing => self.finish(),
            MicTestPhase::Idle => {}
        }
    }

    /// Adds a processed block to the current recording; at 20 s,
    /// the recording stops and playback begins.
    pub(crate) fn record(&mut self, block: &[f32]) {
        if self.phase != MicTestPhase::Recording {
            return;
        }
        let room = MAX_TEST_SAMPLES - self.recording.len();
        self.recording
            .extend_from_slice(&block[..block.len().min(room)]);
        if self.recording.len() == MAX_TEST_SAMPLES {
            self.play();
        }
    }

    /// Adds the rest of the playback to what the speaker plays; at the
    /// end of the recording, the test is over.
    pub(crate) fn replay_into(&mut self, out: &mut [f32]) {
        if self.phase != MicTestPhase::Playing {
            return;
        }
        let end = (self.position + out.len()).min(self.recording.len());
        for (sample, recorded) in out.iter_mut().zip(&self.recording[self.position..end]) {
            *sample += recorded;
        }
        self.position = end;
        if self.position == self.recording.len() {
            self.finish();
        }
    }

    fn play(&mut self) {
        self.position = 0;
        self.phase = MicTestPhase::Playing;
    }

    /// End of the test: the 20 s buffer is returned.
    fn finish(&mut self) {
        self.recording = Vec::new();
        self.position = 0;
        self.phase = MicTestPhase::Idle;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::BLOCK_SAMPLES;

    fn replay_all(test: &mut MicTest) -> Vec<f32> {
        let mut played = Vec::new();
        while test.phase() == MicTestPhase::Playing {
            let mut out = [0.0; 960];
            test.replay_into(&mut out);
            played.extend_from_slice(&out);
        }
        played
    }

    /// F127: the recording is bounded to 20 s, then replayed by itself.
    #[test]
    fn the_recording_is_bounded_to_20_seconds() {
        let mut test = MicTest::default();
        test.apply(MicTestAction::Start);
        let capacity = test.recording.capacity();
        for _ in 0..2_500 {
            test.record(&[0.1; BLOCK_SAMPLES]);
        }
        assert_eq!(test.phase(), MicTestPhase::Playing);
        assert_eq!(test.recording.len(), 20 * 48_000);
        assert_eq!(test.recording.capacity(), capacity, "no reallocation");
        let played = replay_all(&mut test);
        assert_eq!(played.iter().filter(|s| **s != 0.0).count(), 20 * 48_000);
        assert_eq!(test.phase(), MicTestPhase::Idle);
    }

    /// F127: stopped earlier, the recording is replayed as is.
    #[test]
    fn stopped_early_the_recording_is_replayed_as_is() {
        let mut test = MicTest::default();
        test.record(&[0.5; BLOCK_SAMPLES]);
        assert_eq!(test.phase(), MicTestPhase::Idle, "rien hors enregistrement");
        test.apply(MicTestAction::Start);
        for index in 0..150 {
            test.record(&[index as f32 / 1_000.0; BLOCK_SAMPLES]);
        }
        test.apply(MicTestAction::Stop);
        assert_eq!(test.phase(), MicTestPhase::Playing);
        let played = replay_all(&mut test);
        assert_eq!(played.len(), 150 * BLOCK_SAMPLES);
        assert_eq!(played[149 * BLOCK_SAMPLES], 0.149);
    }

    #[test]
    fn the_replay_can_be_stopped_and_an_empty_test_ends_at_once() {
        let mut test = MicTest::default();
        test.apply(MicTestAction::Start);
        test.record(&[0.5; BLOCK_SAMPLES * 4]);
        test.apply(MicTestAction::Stop);
        let mut out = [0.0; BLOCK_SAMPLES];
        test.replay_into(&mut out);
        assert_eq!(out, [0.5; BLOCK_SAMPLES]);
        test.apply(MicTestAction::Stop);
        assert_eq!(test.phase(), MicTestPhase::Idle);
        test.replay_into(&mut out);
        assert_eq!(out, [0.5; BLOCK_SAMPLES], "nothing more is added");

        test.apply(MicTestAction::Start);
        test.apply(MicTestAction::Stop);
        assert_eq!(test.phase(), MicTestPhase::Idle);
    }

    /// Settings left: the test stops dead, without playback.
    #[test]
    fn a_cancelled_test_ends_without_replay() {
        let mut test = MicTest::default();
        test.apply(MicTestAction::Start);
        test.record(&[0.5; BLOCK_SAMPLES]);
        test.apply(MicTestAction::Cancel);
        assert_eq!(test.phase(), MicTestPhase::Idle);
        let mut out = [0.0; BLOCK_SAMPLES];
        test.replay_into(&mut out);
        assert_eq!(out, [0.0; BLOCK_SAMPLES]);
    }
}

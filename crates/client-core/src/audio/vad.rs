//! Threshold voice detection (F20): one speaks as soon as a block exceeds the
//! threshold, and stays so for a hold time after the last loud
//! block, so as not to chop word endings. The transitions are used to
//! send `set_speaking` (F25).

use disvoice_protocol::SpeakingState;

use super::level::Level;
use super::settings::VoiceThreshold;

/// Hold time after the last block above the threshold, in
/// 10 ms blocks (300 ms).
pub(crate) const HOLD_BLOCKS: u32 = 30;

/// Voice detector of a microphone.
#[derive(Debug)]
pub(crate) struct VoiceDetector {
    threshold: VoiceThreshold,
    state: SpeakingState,
    /// Blocks remaining before going back to silence.
    hold: u32,
}

impl VoiceDetector {
    pub(crate) fn new(threshold: VoiceThreshold) -> Self {
        Self {
            threshold,
            state: SpeakingState::Silent,
            hold: 0,
        }
    }

    pub(crate) fn set_threshold(&mut self, threshold: VoiceThreshold) {
        self.threshold = threshold;
    }

    pub(crate) fn state(&self) -> SpeakingState {
        self.state
    }

    /// Takes the level of a 10 ms block into account; returns the new state
    /// if it changed.
    pub(crate) fn update(&mut self, level: Level) -> Option<SpeakingState> {
        if level.exceeds(self.threshold) {
            self.hold = HOLD_BLOCKS;
            return self.transition(SpeakingState::Speaking);
        }
        match self.state {
            SpeakingState::Silent => None,
            SpeakingState::Speaking if self.hold > 1 => {
                self.hold -= 1;
                None
            }
            SpeakingState::Speaking => self.silence(),
        }
    }

    /// Switches immediately to speech (push-to-talk pressed); returns the
    /// possible transition.
    pub(crate) fn speak(&mut self) -> Option<SpeakingState> {
        self.hold = 0;
        self.transition(SpeakingState::Speaking)
    }

    /// Speech whatever the level (priority speaker key held, F430), while
    /// still listening to it: a voice detected at the release goes on.
    pub(crate) fn speak_over(&mut self, level: Level) -> Option<SpeakingState> {
        self.hold = if level.exceeds(self.threshold) {
            HOLD_BLOCKS
        } else {
            self.hold.saturating_sub(1)
        };
        self.transition(SpeakingState::Speaking)
    }

    /// Switches immediately back to silence (microphone muted); returns the
    /// possible transition.
    pub(crate) fn silence(&mut self) -> Option<SpeakingState> {
        self.hold = 0;
        self.transition(SpeakingState::Silent)
    }

    fn transition(&mut self, state: SpeakingState) -> Option<SpeakingState> {
        if self.state == state {
            return None;
        }
        self.state = state;
        Some(state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(dbfs: f32) -> Level {
        Level::of(&[10f32.powf(dbfs / 20.0)])
    }

    #[test]
    fn speech_above_threshold_starts_and_hold_delays_the_end() {
        let mut detector = VoiceDetector::new(VoiceThreshold::from_dbfs(-40.0).unwrap());
        assert_eq!(detector.update(level(-60.0)), None);
        assert_eq!(detector.update(level(-20.0)), Some(SpeakingState::Speaking));
        assert_eq!(detector.update(level(-20.0)), None);
        // End of word: we stay "speaking" during the hold.
        for _ in 1..HOLD_BLOCKS {
            assert_eq!(detector.update(level(-60.0)), None);
            assert_eq!(detector.state(), SpeakingState::Speaking);
        }
        assert_eq!(detector.update(level(-60.0)), Some(SpeakingState::Silent));
        assert_eq!(detector.update(level(-60.0)), None);
    }

    #[test]
    fn a_short_pause_does_not_cut_the_speech() {
        let mut detector = VoiceDetector::new(VoiceThreshold::default());
        detector.update(level(-10.0));
        for _ in 0..HOLD_BLOCKS / 2 {
            assert_eq!(detector.update(level(-90.0)), None);
        }
        // Speech resumes: the hold starts again from zero.
        assert_eq!(detector.update(level(-10.0)), None);
        for _ in 1..HOLD_BLOCKS {
            assert_eq!(detector.update(level(-90.0)), None);
        }
        assert_eq!(detector.update(level(-90.0)), Some(SpeakingState::Silent));
    }

    #[test]
    fn the_threshold_is_adjustable_and_silence_is_immediate() {
        let mut detector = VoiceDetector::new(VoiceThreshold::from_dbfs(-20.0).unwrap());
        assert_eq!(detector.update(level(-30.0)), None);
        detector.set_threshold(VoiceThreshold::from_dbfs(-35.0).unwrap());
        assert_eq!(detector.update(level(-30.0)), Some(SpeakingState::Speaking));
        assert_eq!(detector.silence(), Some(SpeakingState::Silent));
        assert_eq!(detector.silence(), None);
    }

    /// F430: at the release of the priority speaker key, a detected voice
    /// goes on with what remains of its hold, a voice under the threshold
    /// stops at once.
    #[test]
    fn speech_forced_by_a_key_goes_on_only_if_a_voice_is_detected() {
        let mut detector = VoiceDetector::new(VoiceThreshold::from_dbfs(-40.0).unwrap());
        assert_eq!(
            detector.speak_over(level(-60.0)),
            Some(SpeakingState::Speaking)
        );
        assert_eq!(detector.speak_over(level(-60.0)), None);
        assert_eq!(detector.update(level(-60.0)), Some(SpeakingState::Silent));

        detector.speak_over(level(-20.0));
        for _ in 0..10 {
            detector.speak_over(level(-60.0));
        }
        for _ in 11..HOLD_BLOCKS {
            assert_eq!(detector.update(level(-60.0)), None);
        }
        assert_eq!(detector.update(level(-60.0)), Some(SpeakingState::Silent));
    }
}

//! Détection de voix à seuil (F20) : on parle dès qu'un bloc dépasse le
//! seuil, et on le reste pendant un temps de maintien après le dernier bloc
//! fort, pour ne pas hacher les fins de mots. Les transitions servent à
//! envoyer `set_speaking` (F25).

use disvoice_protocol::SpeakingState;

use super::level::Level;
use super::settings::VoiceThreshold;

/// Temps de maintien après le dernier bloc au-dessus du seuil, en blocs de
/// 10 ms (300 ms).
pub(crate) const HOLD_BLOCKS: u32 = 30;

/// Détecteur de voix d'un micro.
#[derive(Debug)]
pub(crate) struct VoiceDetector {
    threshold: VoiceThreshold,
    state: SpeakingState,
    /// Blocs restant avant de repasser en silence.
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

    /// Prend en compte le niveau d'un bloc de 10 ms ; rend le nouvel état
    /// s'il a changé.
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

    /// Passe immédiatement en parole (push-to-talk enfoncé) ; rend la
    /// transition éventuelle.
    pub(crate) fn speak(&mut self) -> Option<SpeakingState> {
        self.hold = 0;
        self.transition(SpeakingState::Speaking)
    }

    /// Repasse immédiatement en silence (micro coupé) ; rend la transition
    /// éventuelle.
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
        // Fin de mot : on reste « parle » pendant le maintien.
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
        // La parole reprend : le maintien repart de zéro.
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
}

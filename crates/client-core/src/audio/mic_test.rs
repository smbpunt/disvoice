//! « Tester mon micro » (F127), type pur : on enregistre jusqu'à
//! 20 secondes la voix telle qu'elle partirait (après gain, annulation
//! d'écho et réduction de bruit choisie), on arrête quand on veut, puis
//! elle est rejouée localement. Rien n'est envoyé : la porte du micro reste
//! fermée pendant tout le test.
//!
//! Le tampon de 20 s est réservé d'un coup au début de l'enregistrement,
//! sur le thread de traitement : aucune réallocation ensuite, et rien dans
//! les rappels temps réel.

use super::SAMPLE_RATE;

/// Durée maximale d'un enregistrement, en secondes.
pub(crate) const MAX_TEST_SECONDS: usize = 20;

/// Échantillons d'un enregistrement de 20 s.
const MAX_TEST_SAMPLES: usize = MAX_TEST_SECONDS * SAMPLE_RATE as usize;

/// Étape du test du micro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MicTestPhase {
    /// Pas de test.
    #[default]
    Idle,
    /// Enregistrement, 20 s au plus.
    Recording,
    /// Relecture de l'enregistrement.
    Playing,
}

/// Action de l'utilisateur sur le test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MicTestAction {
    /// Commence un enregistrement (en abandonnant un test en cours).
    Start,
    /// Arrête l'enregistrement, qui est alors rejoué, ou la relecture.
    Stop,
    /// Abandonne le test, sans relecture (réglages quittés).
    Cancel,
}

/// Test du micro.
#[derive(Debug, Default)]
pub(crate) struct MicTest {
    phase: MicTestPhase,
    recording: Vec<f32>,
    /// Prochain échantillon rejoué.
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

    /// Ajoute un bloc traité à l'enregistrement en cours ; à 20 s,
    /// l'enregistrement s'arrête et la relecture commence.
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

    /// Ajoute la suite de la relecture à ce que joue le haut-parleur ; à la
    /// fin de l'enregistrement, le test est terminé.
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

    /// Fin du test : le tampon de 20 s est rendu.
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

    /// F127 : l'enregistrement est borné à 20 s, puis rejoué de lui-même.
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
        assert_eq!(test.recording.capacity(), capacity, "aucune réallocation");
        let played = replay_all(&mut test);
        assert_eq!(played.iter().filter(|s| **s != 0.0).count(), 20 * 48_000);
        assert_eq!(test.phase(), MicTestPhase::Idle);
    }

    /// F127 : arrêté plus tôt, l'enregistrement est rejoué tel quel.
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
        assert_eq!(out, [0.5; BLOCK_SAMPLES], "plus rien n'est ajouté");

        test.apply(MicTestAction::Start);
        test.apply(MicTestAction::Stop);
        assert_eq!(test.phase(), MicTestPhase::Idle);
    }

    /// Réglages quittés : le test s'arrête net, sans relecture.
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

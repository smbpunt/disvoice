//! Tests de la chaîne d'émission sur des signaux générés.

use super::*;
use crate::audio::test_signals::sine;
use crate::audio::vad::HOLD_BLOCKS;

/// Réglages où un sinus passe tel quel : la réduction de bruit (entraînée
/// sur de la parole) atténuerait un son pur, et elle est testée à part.
fn plain_settings() -> AudioSettings {
    AudioSettings {
        noise_suppression: Toggle::Off,
        echo_cancellation: Toggle::Off,
        ..AudioSettings::default()
    }
}

fn pipeline(settings: &AudioSettings) -> CapturePipeline {
    CapturePipeline::new(settings, Bitrate::DEFAULT).unwrap()
}

/// Passe `blocks` blocs de 10 ms d'un signal (sinus d'amplitude donnée,
/// 0 pour le silence) ; rend les sorties.
fn feed(pipeline: &mut CapturePipeline, amplitude: f32, blocks: usize) -> Vec<BlockOutput> {
    let signal = sine(440.0, amplitude, blocks * BLOCK_SAMPLES);
    signal
        .as_chunks::<BLOCK_SAMPLES>()
        .0
        .iter()
        .map(|block| pipeline.process(*block))
        .collect()
}

fn frames(outputs: &[BlockOutput]) -> Vec<u64> {
    outputs
        .iter()
        .filter_map(|output| output.frame.as_ref().map(|frame| frame.sequence))
        .collect()
}

fn transitions(outputs: &[BlockOutput]) -> Vec<SpeakingState> {
    outputs
        .iter()
        .filter_map(|output| output.speaking)
        .collect()
}

#[test]
fn only_speech_is_encoded_and_the_hold_keeps_word_endings() {
    let mut capture = pipeline(&plain_settings());
    let silence = feed(&mut capture, 0.0, 50);
    assert!(frames(&silence).is_empty() && transitions(&silence).is_empty());

    let speech = feed(&mut capture, 0.3, 50);
    assert_eq!(transitions(&speech), [SpeakingState::Speaking]);
    // 500 ms de parole : 25 trames, numérotées après les 25 de silence.
    assert_eq!(frames(&speech), (25..50).collect::<Vec<_>>());
    assert!(
        speech
            .iter()
            .all(|output| output.frame.as_ref().is_none_or(|f| !f.payload.is_empty()))
    );

    // Le maintien prolonge l'envoi de 300 ms, puis la parole s'arrête.
    let after = feed(&mut capture, 0.0, 50);
    assert_eq!(transitions(&after), [SpeakingState::Silent]);
    let hold_frames = (HOLD_BLOCKS / 2) as u64;
    assert_eq!(frames(&after), (50..50 + hold_frames).collect::<Vec<_>>());
}

#[test]
fn the_microphone_level_is_reported_for_every_block() {
    let mut capture = pipeline(&plain_settings());
    let quiet = feed(&mut capture, 0.001, 10);
    let loud = feed(&mut capture, 0.3, 10);
    assert!(quiet.iter().all(|output| output.level.dbfs() < -50.0));
    assert!(
        loud.iter()
            .all(|output| (output.level.dbfs() + 13.5).abs() < 0.5)
    );
}

#[test]
fn the_threshold_decides_what_counts_as_speech() {
    let mut settings = plain_settings();
    settings.threshold = VoiceThreshold::from_dbfs(-20.0).unwrap();
    let mut capture = pipeline(&settings);
    // Sinus à -23 dBFS : sous le seuil.
    assert!(frames(&feed(&mut capture, 0.1, 20)).is_empty());
    capture.set_threshold(VoiceThreshold::from_dbfs(-30.0).unwrap());
    assert_eq!(frames(&feed(&mut capture, 0.1, 20)).len(), 10);
}

#[test]
fn gain_is_applied_before_detection() {
    let mut capture = pipeline(&plain_settings());
    let before = feed(&mut capture, 0.01, 5)[4].level.dbfs();
    capture.set_gain(MicGain::from_db(20.0).unwrap());
    let after = feed(&mut capture, 0.01, 5)[4].level.dbfs();
    assert!((after - before - 20.0).abs() < 0.1, "{before} → {after}");
}

#[test]
fn muted_microphone_sends_nothing_and_stops_speaking() {
    for mute in [MuteState::MicMuted, MuteState::Deafened] {
        let mut capture = pipeline(&plain_settings());
        assert_eq!(
            transitions(&feed(&mut capture, 0.3, 4)),
            [SpeakingState::Speaking]
        );
        assert_eq!(capture.set_mute(mute), Some(SpeakingState::Silent));
        let muted = feed(&mut capture, 0.3, 50);
        assert!(frames(&muted).is_empty() && transitions(&muted).is_empty());
        // Le niveau reste mesuré (réglage du seuil micro coupé).
        assert!(muted[0].level.dbfs() > -20.0);

        assert_eq!(capture.set_mute(MuteState::Open), None);
        let open = feed(&mut capture, 0.3, 4);
        assert_eq!(transitions(&open), [SpeakingState::Speaking]);
        assert_eq!(frames(&open).len(), 2);
    }
}

#[test]
fn bitrate_and_processing_stages_can_change_while_running() {
    let mut capture = pipeline(&AudioSettings::default());
    capture
        .set_bitrate(Bitrate::from_kbps(128).unwrap())
        .unwrap();
    capture.set_noise_suppression(Toggle::Off);
    capture.set_echo_cancellation(Toggle::Off);
    capture.set_echo_cancellation(Toggle::On);
    assert_eq!(frames(&feed(&mut capture, 0.3, 10)).len(), 5);
}

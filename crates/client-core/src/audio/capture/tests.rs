//! Tests of the transmit chain on generated signals.

use super::*;
use crate::audio::gate::RELEASE_BLOCKS;
use crate::audio::test_signals::{rms, sine, white_noise};
use crate::audio::vad::HOLD_BLOCKS;

/// Settings where a sine passes as is: noise reduction (trained
/// on speech) would attenuate a pure tone, and it is tested separately.
fn plain_settings() -> AudioSettings {
    AudioSettings {
        noise_reduction: NoiseReduction::Off,
        echo_cancellation: Toggle::Off,
        ..AudioSettings::default()
    }
}

fn pipeline(settings: &AudioSettings) -> CapturePipeline {
    CapturePipeline::new(settings, AdminMute::Free, Bitrate::DEFAULT).unwrap()
}

/// Passes `blocks` 10 ms blocks of a signal (sine of given amplitude,
/// 0 for silence); returns the outputs.
fn feed(pipeline: &mut CapturePipeline, amplitude: f32, blocks: usize) -> Vec<BlockOutput> {
    feed_with(pipeline, amplitude, blocks, KeyPosition::Up)
}

/// Like [`feed`], the push-to-talk key being in `key`.
fn feed_with(
    pipeline: &mut CapturePipeline,
    amplitude: f32,
    blocks: usize,
    key: KeyPosition,
) -> Vec<BlockOutput> {
    let signal = sine(440.0, amplitude, blocks * BLOCK_SAMPLES);
    signal
        .as_chunks::<BLOCK_SAMPLES>()
        .0
        .iter()
        .map(|block| process(pipeline, *block, key))
        .collect()
}

/// One block captured entirely after any opening, the key being in `key`.
fn process(
    pipeline: &mut CapturePipeline,
    samples: [f32; BLOCK_SAMPLES],
    key: KeyPosition,
) -> BlockOutput {
    pipeline.set_push_to_talk(key);
    pipeline.take_opening();
    pipeline.process(CapturedBlock { samples, stale: 0 })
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
    // 500 ms of speech: 25 frames, numbered after the 25 of silence.
    assert_eq!(frames(&speech), (25..50).collect::<Vec<_>>());
    assert!(
        speech
            .iter()
            .all(|output| output.frame.as_ref().is_none_or(|f| !f.payload.is_empty()))
    );

    // The hold extends sending by 300 ms, then speech stops.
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
    // Sine at -23 dBFS: below the threshold.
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
        // The level stays measured (setting of the muted microphone threshold).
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
    capture.set_noise_reduction(NoiseReduction::Off);
    capture.set_echo_cancellation(Toggle::Off);
    capture.set_echo_cancellation(Toggle::On);
    assert_eq!(frames(&feed(&mut capture, 0.3, 10)).len(), 5);
}

/// F26: the bitrate of the channel crosses the one where the encoder changes,
/// in the middle of a frame then between two: none is missing.
#[test]
fn no_frame_is_lost_when_the_bitrate_changes_the_encoder() {
    let mut capture = pipeline(&plain_settings());
    let mut sent = frames(&feed(&mut capture, 0.3, 11));
    for (kbps, blocks) in [(96, 11), (64, 10), (128, 9), (32, 9)] {
        capture
            .set_bitrate(Bitrate::from_kbps(kbps).unwrap())
            .unwrap();
        sent.extend(frames(&feed(&mut capture, 0.3, blocks)));
    }
    assert_eq!(sent, (0..25).collect::<Vec<_>>());
}

fn push_to_talk() -> AudioSettings {
    AudioSettings {
        activation: Activation::PushToTalk,
        ..plain_settings()
    }
}

/// F102: in push-to-talk, nothing goes out without a press, even loud; everything goes out
/// during the press, even faint, and still 200 ms after the release.
#[test]
fn push_to_talk_sends_only_while_pressed_and_200_ms_after() {
    let mut capture = pipeline(&push_to_talk());
    let loud = feed_with(&mut capture, 0.5, 100, KeyPosition::Up);
    assert!(frames(&loud).is_empty() && transitions(&loud).is_empty());

    let pressed = feed_with(&mut capture, 0.0001, 20, KeyPosition::Down);
    assert_eq!(transitions(&pressed), [SpeakingState::Speaking]);
    assert_eq!(frames(&pressed), (50..60).collect::<Vec<_>>());

    let released = feed_with(&mut capture, 0.0001, 40, KeyPosition::Up);
    assert_eq!(transitions(&released), [SpeakingState::Silent]);
    let hold_frames = u64::from(RELEASE_BLOCKS / 2);
    assert_eq!(
        frames(&released),
        (60..60 + hold_frames).collect::<Vec<_>>()
    );
}

/// F102: muted microphone or cut by an admin take precedence over the key.
#[test]
fn mutes_override_the_pressed_key() {
    let mut capture = pipeline(&push_to_talk());
    assert_eq!(
        transitions(&feed_with(&mut capture, 0.3, 4, KeyPosition::Down)),
        [SpeakingState::Speaking]
    );
    assert_eq!(
        capture.set_admin_mute(AdminMute::Muted),
        Some(SpeakingState::Silent)
    );
    assert!(frames(&feed_with(&mut capture, 0.3, 20, KeyPosition::Down)).is_empty());
    assert_eq!(capture.set_admin_mute(AdminMute::Free), None);
    assert_eq!(capture.set_mute(MuteState::MicMuted), None);
    assert!(frames(&feed_with(&mut capture, 0.3, 20, KeyPosition::Down)).is_empty());
    capture.set_mute(MuteState::Open);
    assert_eq!(
        frames(&feed_with(&mut capture, 0.3, 4, KeyPosition::Down)).len(),
        2
    );

    capture.set_activation(Activation::Voice);
    assert_eq!(frames(&feed(&mut capture, 0.3, 4)).len(), 2);
}

/// F127: during the test, nothing goes out; the processed voice is recorded,
/// then replayed with the chosen noise reduction.
#[test]
fn the_mic_test_records_the_processed_voice_and_sends_nothing() {
    let replay = |level: NoiseReduction| {
        let settings = AudioSettings {
            noise_reduction: level,
            ..plain_settings()
        };
        let mut capture = pipeline(&settings);
        wait_until_applied(&mut capture, level);
        assert_eq!(capture.mic_test(MicTestAction::Start), None);
        let noise = white_noise(0.05, 100 * BLOCK_SAMPLES, 3);
        let mut sent = 0;
        for block in noise.as_chunks::<BLOCK_SAMPLES>().0 {
            let output = process(&mut capture, *block, KeyPosition::Down);
            sent += usize::from(output.frame.is_some() || output.speaking.is_some());
        }
        assert_eq!(sent, 0);
        assert_eq!(capture.applied_level(), level);
        assert_eq!(capture.mic_test(MicTestAction::Stop), None);
        let mut played = Vec::new();
        while capture.mic_test_phase() == MicTestPhase::Playing {
            assert!(frames(&feed(&mut capture, 0.3, 2)).is_empty());
            let mut frame = [0.0; FRAME_SAMPLES];
            capture.replay_into(&mut frame);
            played.extend_from_slice(&frame);
        }
        assert_eq!(played.len(), noise.len());
        (rms(&noise[24_000..]), rms(&played[24_000..]))
    };
    let (input, untouched) = replay(NoiseReduction::Off);
    assert_eq!(input, untouched);
    let (input, denoised) = replay(NoiseReduction::Standard);
    let standard_db = 20.0 * (input / denoised).log10();
    assert!(standard_db > 10.0, "reduction of {standard_db} dB");
    // "Advanced" (DeepFilterNet): the playback is that of this level,
    // which smothers this noise far more than RNNoise.
    #[cfg(feature = "deepfilter")]
    {
        let (input, denoised) = replay(NoiseReduction::Advanced);
        let advanced_db = 20.0 * (input / denoised.max(1e-9)).log10();
        assert!(
            advanced_db > standard_db + 10.0,
            "\"Advanced\" {advanced_db} dB, \"Standard\" {standard_db} dB"
        );
    }
}

/// Runs the chain on silence until the chosen reduction level
/// is applied ("Advanced" is built separately).
fn wait_until_applied(capture: &mut CapturePipeline, level: NoiseReduction) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while capture.denoise.applied() != level {
        assert!(
            std::time::Instant::now() < deadline,
            "{level:?} never applied"
        );
        feed(capture, 0.0, 1);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

//! Interface sounds (F58–F60) and microphone test (F127).

use super::*;

/// Starts a sound then runs 300 ms, microphone silent. Returns what was
/// played and the number of frames sent.
fn cue_heard(rig: &mut Rig, kind: CueKind) -> (Vec<f32>, usize) {
    rig.sent();
    rig.played.clear();
    rig.commands.send(Command::Cue(kind)).unwrap();
    for _ in 0..30 {
        rig.tick(&[0.0; 480]);
    }
    (std::mem::take(&mut rig.played), rig.sent().len())
}

/// F59: the sound is mixed locally and never joins the transmit
/// chain: no microphone level, no voice activation, no frame, with
/// or without echo cancellation (of which it is the reference).
#[test]
fn a_cue_is_played_locally_and_never_sent() {
    for echo_cancellation in [Toggle::Off, Toggle::On] {
        let settings = AudioSettings {
            echo_cancellation,
            ..plain_settings()
        };
        let mut rig = rig(settings, SAMPLE_RATE, 1);
        for kind in [CueKind::Joined, CueKind::Left] {
            let (played, sent) = cue_heard(&mut rig, kind);
            assert!(rms(&played) > 0.05, "{}", rms(&played));
            assert_eq!(sent, 0, "{kind:?}");
            assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent);
            assert!(rig.level.borrow().dbfs() < -90.0);
        }
    }
}

/// F60: checkbox unchecked or headset muted, no sound; the volume applies.
#[test]
fn no_cue_when_cues_are_off_or_deafened() {
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 1);
    rig.commands
        .send(Command::CuesEnabled(Toggle::Off))
        .unwrap();
    assert_eq!(rms(&cue_heard(&mut rig, CueKind::Joined).0), 0.0);
    rig.commands.send(Command::CuesEnabled(Toggle::On)).unwrap();
    rig.commands
        .send(Command::Mute(MuteState::Deafened))
        .unwrap();
    assert_eq!(rms(&cue_heard(&mut rig, CueKind::Left).0), 0.0);
    rig.commands
        .send(Command::Mute(MuteState::MicMuted))
        .unwrap();
    let low = CueVolume::from_percent(10).unwrap();
    rig.commands.send(Command::CueVolume(low)).unwrap();
    let quiet = rms(&cue_heard(&mut rig, CueKind::Left).0);
    let normal = CueVolume::default();
    rig.commands.send(Command::CueVolume(normal)).unwrap();
    let loud = rms(&cue_heard(&mut rig, CueKind::Left).0);
    assert!(
        quiet > 0.0 && (loud / quiet - 5.0).abs() < 0.01,
        "{quiet} / {loud}"
    );
}

/// F127: the microphone test records without sending anything, then replays
/// the recording on the speaker; its step is published.
#[test]
fn the_mic_test_is_replayed_locally_and_never_sent() {
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 1);
    rig.commands
        .send(Command::MicTest(MicTestAction::Start))
        .unwrap();
    rig.speak(440.0, 0.3, 1_000);
    assert_eq!(*rig.mic_test.borrow(), MicTestPhase::Recording);
    assert!(rig.sent().is_empty());
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent);
    assert_eq!(rms(&rig.played), 0.0);

    rig.commands
        .send(Command::MicTest(MicTestAction::Stop))
        .unwrap();
    rig.speak(440.0, 0.0, 1_200);
    assert_eq!(*rig.mic_test.borrow(), MicTestPhase::Idle);
    assert!(rig.sent().is_empty());
    // One second of sine replayed, at its level.
    let loud = rig
        .played
        .iter()
        .filter(|sample| sample.abs() > 0.2)
        .count();
    assert!((20_000..=40_000).contains(&loud), "{loud} loud samples");

    // The test finished, the voice resumes.
    rig.speak(440.0, 0.3, 100);
    assert_eq!(rig.sent().len(), 5);
}

/// F127: an abandoned test (settings left) stops without playback, and
/// the voice resumes.
#[test]
fn a_cancelled_mic_test_is_not_replayed() {
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 1);
    rig.commands
        .send(Command::MicTest(MicTestAction::Start))
        .unwrap();
    rig.speak(440.0, 0.3, 500);
    rig.commands
        .send(Command::MicTest(MicTestAction::Cancel))
        .unwrap();
    rig.speak(440.0, 0.0, 600);
    assert_eq!(*rig.mic_test.borrow(), MicTestPhase::Idle);
    assert_eq!(rms(&rig.played), 0.0);
    assert!(rig.sent().is_empty());
    rig.speak(440.0, 0.3, 100);
    assert_eq!(rig.sent().len(), 5);
}

//! Headset muted, the chain stops processing the microphone; every other
//! closing, and whatever uses the processed sound, keeps it working. The level
//! published tells which: silence at rest, however loud the voice.

use super::unheard::IN_COMPANY;
use super::*;
use crate::audio::denoise::NoiseStage;
#[cfg(feature = "deepfilter")]
use crate::audio::denoise::fakes::Scale;

/// Beyond the silence that has to be played before the rest.
const LONG_ENOUGH: usize = 700;

/// Chain in company, level not shown, that ran for a while with `mute`.
fn settled(settings: AudioSettings, admin: AdminMute) -> Rig {
    let mut rig = rig_muted(settings, admin, SAMPLE_RATE, 1);
    rig.commands.send(Command::Unheard(IN_COMPANY)).unwrap();
    rig.order(Command::LevelDisplay(LevelDisplay::Hidden));
    rig.speak(440.0, 0.0, LONG_ENOUGH);
    rig
}

fn with_mute(mute: MuteState) -> AudioSettings {
    AudioSettings {
        mute,
        ..plain_settings()
    }
}

fn resting() -> Rig {
    let mut rig = settled(with_mute(MuteState::Deafened), AdminMute::Free);
    assert!(!rig.works(), "the chain should rest");
    rig
}

impl Rig {
    /// Speaks 20 ms: is the microphone processed?
    fn works(&mut self) -> bool {
        self.speak(440.0, 0.5, 20);
        *self.level.borrow() > Level::SILENCE
    }
}

#[test]
fn the_chain_rests_while_the_headset_is_muted() {
    let mut rig = resting();
    rig.speak(440.0, 0.5, 3_000);
    assert!(!rig.works());
    assert_eq!(rig.sent().len(), 0);
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent);
    // Muted by an admin too, nobody warns me either: it still rests.
    rig.order(Command::AdminMute(AdminMute::Muted));
    assert!(!rig.works());
}

/// Nobody was speaking for a while: the silence that counts is the one played
/// since the headset was muted.
#[test]
fn a_headset_muted_for_a_moment_does_not_stop_the_chain() {
    let mut rig = settled(plain_settings(), AdminMute::Free);
    rig.speak(440.0, 0.0, 3_000);
    rig.order(Command::Mute(MuteState::Deafened));
    rig.speak(440.0, 0.0, 300);
    assert!(rig.works());
    rig.speak(440.0, 0.0, LONG_ENOUGH);
    assert!(!rig.works());
}

/// F443, F102: a voice lost for another reason must still be noticed.
#[test]
fn every_other_closing_keeps_the_chain_working() {
    let key_up = AudioSettings {
        activation: Activation::PushToTalk,
        ..plain_settings()
    };
    let cases = [
        ("microphone muted", with_mute(MuteState::MicMuted), false),
        ("muted by an admin", plain_settings(), true),
        ("key not pressed", key_up, false),
    ];
    for (what, settings, by_admin) in cases {
        let admin = if by_admin {
            AdminMute::Muted
        } else {
            AdminMute::Free
        };
        let mut rig = settled(settings, admin);
        assert!(rig.works(), "{what}");
        assert_eq!(rig.alerts(2_000), 1, "{what}: alert");
        assert!(rig.works(), "{what}: later");
        assert_eq!(rig.sent().len(), 0, "{what}");
    }
    let mut open = settled(plain_settings(), AdminMute::Free);
    assert!(open.works(), "open");
}

/// Headset restored but microphone still muted: watched again at once.
#[test]
fn a_restored_headset_wakes_the_alert() {
    let mut rig = resting();
    rig.order(Command::Mute(MuteState::MicMuted));
    assert!(rig.works());
    assert_eq!(rig.alerts(1_600), 1);
}

/// F443: the alert counts the last 3 s of real time, rest included.
#[test]
fn the_window_of_the_alert_slides_during_the_rest() {
    let mut rig = settled(with_mute(MuteState::MicMuted), AdminMute::Free);
    assert_eq!(rig.alerts(1_400), 0);
    rig.order(Command::Mute(MuteState::Deafened));
    rig.speak(440.0, 0.5, 4_000);
    assert!(!rig.works());
    rig.order(Command::Mute(MuteState::MicMuted));
    assert_eq!(rig.alerts(200), 0, "the voice before the rest is old");
}

/// F20: the audio tab shows the level, headset muted or not.
#[test]
fn the_level_shown_wakes_the_chain() {
    let mut rig = resting();
    rig.order(Command::LevelDisplay(LevelDisplay::Shown));
    assert!(rig.works());
    rig.speak(440.0, 0.5, 3_000);
    assert!(rig.works(), "as long as it is shown");
    assert_eq!(rig.sent().len(), 0);
    rig.order(Command::LevelDisplay(LevelDisplay::Hidden));
    assert!(!rig.works());
}

/// F127: headset muted, the test records and replays the voice of its own
/// time, none of what was said before.
#[test]
fn the_microphone_test_wakes_the_chain() {
    let mut rig = settled(with_mute(MuteState::Deafened), AdminMute::Free);
    // The sound before the rest is loud.
    rig.order(Command::LevelDisplay(LevelDisplay::Shown));
    rig.speak(440.0, 0.5, 200);
    rig.order(Command::LevelDisplay(LevelDisplay::Hidden));
    rig.speak(440.0, 0.0, 200);
    assert_eq!(rig.sent().len(), 0);
    rig.order(Command::MicTest(MicTestAction::Start));
    rig.speak(440.0, 0.0, 100);
    rig.speak(440.0, 0.3, 300);
    rig.order(Command::MicTest(MicTestAction::Stop));
    rig.played.clear();
    rig.speak(440.0, 0.0, 600);
    let heard: Vec<bool> = rig
        .played
        .iter()
        .map(|sample| sample.abs() > 0.01)
        .collect();
    let first = heard.iter().position(|loud| *loud).expect("replayed");
    let last = heard.iter().rposition(|loud| *loud).unwrap();
    let ms = (last - first) / 48;
    assert!((290..=310).contains(&ms), "{ms} ms of voice replayed");
    assert_eq!(*rig.mic_test.borrow(), MicTestPhase::Idle);
    rig.speak(440.0, 0.0, LONG_ENOUGH);
    assert!(!rig.works(), "rests again after the test");
}

/// F137: "Headset muted" is still being played; its echo comes back to a
/// microphone that may reopen at any time.
#[test]
fn the_chain_works_as_long_as_a_sound_is_played() {
    let mut rig = settled(plain_settings(), AdminMute::Free);
    rig.order(Command::Mute(MuteState::Deafened));
    rig.order(Command::Cue(CueKind::Deafened));
    rig.speak(440.0, 0.0, 500);
    assert!(rig.works(), "the sound has just ended");
    rig.speak(440.0, 0.0, LONG_ENOUGH);
    assert!(!rig.works());
    rig.order(Command::Cue(CueKind::Deafened));
    rig.speak(440.0, 0.0, 50);
    assert!(rig.works(), "played again");
}

/// F126: a level chosen headset muted is applied, or refused, all the same.
#[cfg(feature = "deepfilter")]
#[test]
fn a_noise_level_chosen_during_the_rest_is_prepared() {
    use crate::audio::denoise::REPLY_TIMEOUT;
    use crate::audio::denoise::fakes::{FakeBuild, failing};
    for ready in [true, false] {
        let mut rig = settled(with_mute(MuteState::Deafened), AdminMute::Free);
        let fake = if ready {
            FakeBuild::new(|| Ok(Box::new(Scale(1.0))))
        } else {
            failing()
        };
        let stage = NoiseStage::with(
            NoiseReduction::Standard,
            || Box::new(Scale(1.0)),
            fake.build,
            REPLY_TIMEOUT,
        );
        rig.worker.capture.replace_noise_stage(stage);
        assert!(!rig.works(), "Standard is applied");
        rig.order(Command::NoiseReduction(NoiseReduction::Advanced));
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while rig.works() {
            assert!(std::time::Instant::now() < deadline, "never settled");
            std::thread::sleep(Duration::from_millis(1));
        }
        let (applied, status) = if ready {
            (NoiseReduction::Advanced, NoiseStatus::AsChosen)
        } else {
            (NoiseReduction::Standard, NoiseStatus::AdvancedUnavailable)
        };
        assert_eq!(rig.worker.capture.applied_level(), applied);
        assert_eq!(*rig.noise.borrow(), status);
        // Given up between two blocks, it is returned all the same.
        rig.order(Command::NoiseReduction(NoiseReduction::Standard));
        rig.speak(440.0, 0.0, 30);
        rig.commands
            .send(Command::NoiseReduction(NoiseReduction::Advanced))
            .unwrap();
        rig.order(Command::NoiseReduction(NoiseReduction::Standard));
        rig.speak(440.0, 0.0, 30);
        assert!(!rig.worker.capture.advanced_ready());
        assert!(!rig.works());
    }
}

/// The reducers still know the background noise: just after a rest, it is
/// removed at once. How well varies as much from one noise to another as with
/// or without the rest, hence a fixed bound.
#[test]
fn no_burst_of_noise_follows_the_rest() {
    let levels = [
        NoiseReduction::Standard,
        #[cfg(feature = "deepfilter")]
        NoiseReduction::Advanced,
    ];
    for level in levels {
        let rested = noise_after_the_headset(level, LevelDisplay::Hidden);
        let worked = noise_after_the_headset(level, LevelDisplay::Shown);
        println!("{level:?}: {rested} dBFS after a rest, {worked} without");
        // The noise itself is at -39 dBFS.
        assert!(rested < -49.0, "{level:?}: {rested} dBFS");
    }
}

/// Steady noise, headset muted for 2 s, then restored: what is left of the
/// noise over the next 300 ms, in dBFS.
fn noise_after_the_headset(level: NoiseReduction, display: LevelDisplay) -> f32 {
    let noise = white_noise(0.02, 48_000, 21);
    let settings = AudioSettings {
        echo_cancellation: Toggle::On,
        ..plain_settings()
    };
    let mut rig = rig(settings, SAMPLE_RATE, 1);
    let stage = NoiseStage::patient(level);
    rig.worker.capture.replace_noise_stage(stage);
    rig.order(Command::LevelDisplay(display));
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while rig.worker.capture.applied_level() != level {
        assert!(std::time::Instant::now() < deadline, "never applied");
        rig.tick(&noise[..480]);
        std::thread::sleep(Duration::from_millis(1));
    }
    rig.hear(&noise, 3_000);
    rig.order(Command::Mute(MuteState::Deafened));
    rig.hear(&noise, 2_000);
    if display == LevelDisplay::Hidden {
        assert_eq!(*rig.level.borrow(), Level::SILENCE, "no rest");
    }
    rig.order(Command::Mute(MuteState::Open));
    rig.hear(&noise, 300)
}

impl Rig {
    /// The microphone captures `sound`, repeated, for `ms`: mean level after
    /// processing, in dBFS.
    fn hear(&mut self, sound: &[f32], ms: usize) -> f32 {
        let mut energy = 0.0;
        for block in sound.chunks(480).cycle().take(ms / 10) {
            self.tick(block);
            energy += 10f32.powf(self.level.borrow().dbfs() / 10.0);
        }
        10.0 * (energy / (ms / 10) as f32).log10()
    }
}

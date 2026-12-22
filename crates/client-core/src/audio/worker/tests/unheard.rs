//! F443, F444: the "nobody hears you" alert through the whole chain, and
//! what gives it again or not. None of it ever goes out (F447).

use super::*;
use crate::audio::denoise::fakes::Scale;
use crate::audio::denoise::{BuildStandard, NoiseStage};
use crate::audio::unheard::{Company, UnheardSettings};

pub(super) const IN_COMPANY: UnheardSettings = UnheardSettings {
    alert: Toggle::On,
    push_to_talk: Toggle::On,
    company: Company::Accompanied,
};

impl Rig {
    fn order(&mut self, command: Command) {
        self.commands.send(command).unwrap();
        assert_eq!(self.worker.step(), Flow::Continue);
    }

    /// Speaks for `ms`; returns the alerts given meanwhile.
    pub(super) fn alerts(&mut self, ms: usize) -> u64 {
        let before = *self.unheard.borrow();
        self.speak(440.0, 0.5, ms);
        *self.unheard.borrow() - before
    }

    /// Like [`Self::alerts`], nothing going out: neither a frame nor speech.
    fn alerts_alone(&mut self, ms: usize) -> u64 {
        self.sent();
        self.speaking.borrow_and_update();
        let alerts = self.alerts(ms);
        assert_eq!(self.sent().len(), 0, "frames sent");
        assert!(!self.speaking.has_changed().unwrap(), "speech said");
        alerts
    }
}

/// Chain in company, ready to be cut.
fn in_company(activation: Activation) -> Rig {
    let settings = AudioSettings {
        activation,
        ..plain_settings()
    };
    let mut rig = rig(settings, SAMPLE_RATE, 1);
    rig.order(Command::Unheard(IN_COMPANY));
    rig
}

fn mute(state: MuteState) -> Command {
    Command::Mute(state)
}

/// F443: a cough does nothing; a voice alerts once, however long it lasts.
#[test]
fn a_long_voice_alerts_once_and_a_cough_never() {
    let mut rig = in_company(Activation::Voice);
    rig.order(mute(MuteState::MicMuted));
    assert_eq!(rig.alerts_alone(200), 0, "cough");
    rig.speak(440.0, 0.0, 4_000);
    assert_eq!(rig.alerts_alone(1_400), 0, "less than 1.5 s");
    assert_eq!(rig.alerts_alone(200), 1);
    assert_eq!(rig.alerts_alone(20_000), 0, "same voice, same cut");
}

/// F443: the count starts again at each closing: what was counted before the
/// microphone reopened, or said while it was open, is worth nothing.
#[test]
fn the_count_starts_again_at_each_closing() {
    let mut rig = in_company(Activation::Voice);
    rig.order(mute(MuteState::MicMuted));
    assert_eq!(rig.alerts_alone(1_400), 0);
    rig.order(mute(MuteState::Open));
    assert_eq!(rig.alerts(100), 0);
    rig.order(mute(MuteState::MicMuted));
    assert_eq!(rig.alerts_alone(1_400), 0);
    assert_eq!(rig.alerts_alone(200), 1);
}

/// F444: reopened then cut again, the alert is given again.
#[test]
fn a_reopened_microphone_rearms() {
    let mut rig = in_company(Activation::Voice);
    for _ in 0..3 {
        rig.order(mute(MuteState::MicMuted));
        assert_eq!(rig.alerts_alone(3_000), 1);
        rig.order(mute(MuteState::Open));
        assert_eq!(rig.alerts(3_000), 0, "open");
    }
}

/// F442, F444, M9: key released, the alert is given; a press rearms it, and
/// the 200 ms during which the microphone stays open are not counted.
#[test]
fn a_press_of_the_key_rearms() {
    let mut rig = in_company(Activation::PushToTalk);
    assert_eq!(rig.alerts_alone(3_000), 1);
    rig.keys.push_to_talk.apply(InputEvent::Pressed);
    assert_eq!(rig.alerts(3_000), 0, "key pressed");
    rig.keys.push_to_talk.apply(InputEvent::Released);
    assert_eq!(rig.alerts(1_650), 0, "200 ms still open");
    assert_eq!(rig.alerts_alone(100), 1);
    assert_eq!(rig.alerts_alone(6_000), 0);
}

/// F444: a cut entirely lifted rearms, even key released; muting oneself key
/// released adds a cause and does not.
#[test]
fn a_lifted_cut_rearms_key_released() {
    let mut rig = in_company(Activation::PushToTalk);
    assert_eq!(rig.alerts_alone(3_000), 1);
    rig.order(mute(MuteState::MicMuted));
    assert_eq!(rig.alerts_alone(3_000), 0, "cause added");
    rig.order(mute(MuteState::Open));
    assert_eq!(rig.alerts_alone(3_000), 1, "lifted by the button");
    rig.order(Command::AdminMute(AdminMute::Muted));
    assert_eq!(rig.alerts_alone(3_000), 0, "cause added");
    rig.order(Command::AdminMute(AdminMute::Free));
    assert_eq!(rig.alerts_alone(3_000), 1, "lifted by an admin");
}

/// F444: already alerted, a cause added or one of two lifted changes nothing.
#[test]
fn an_added_cause_does_not_rearm() {
    let mut rig = in_company(Activation::Voice);
    rig.order(mute(MuteState::MicMuted));
    assert_eq!(rig.alerts_alone(3_000), 1);
    rig.order(Command::AdminMute(AdminMute::Muted));
    assert_eq!(rig.alerts_alone(3_000), 0, "an admin too");
    rig.order(mute(MuteState::Open));
    assert_eq!(rig.alerts_alone(3_000), 0, "an admin still");
    rig.order(Command::AdminMute(AdminMute::Free));
    rig.order(mute(MuteState::MicMuted));
    assert_eq!(rig.alerts_alone(3_000), 1, "another cut");
}

/// F442: headset muted, nothing is counted, muted by an admin too or not.
#[test]
fn a_muted_headset_never_alerts() {
    for admin in [AdminMute::Free, AdminMute::Muted] {
        for activation in Activation::ALL {
            let mut rig = in_company(activation);
            rig.order(mute(MuteState::Deafened));
            rig.order(Command::AdminMute(admin));
            assert_eq!(rig.alerts_alone(6_000), 0, "{admin:?} {activation:?}");
            // Nothing was counted: the microphone alone starts from zero.
            rig.order(mute(MuteState::MicMuted));
            assert_eq!(rig.alerts_alone(1_400), 0);
            assert_eq!(rig.alerts_alone(200), 1);
        }
    }
}

/// F442, M12: during the microphone test, nothing is counted.
#[test]
fn the_mic_test_never_alerts() {
    let mut rig = in_company(Activation::PushToTalk);
    rig.order(mute(MuteState::MicMuted));
    rig.order(Command::MicTest(MicTestAction::Start));
    assert_eq!(rig.alerts_alone(6_000), 0);
    rig.order(Command::MicTest(MicTestAction::Cancel));
    assert_eq!(rig.alerts_alone(1_400), 0);
    assert_eq!(rig.alerts_alone(200), 1);
}

/// F442: alone, and before anyone says who is there, nothing is counted.
#[test]
fn alone_never_alerts() {
    let settings = AudioSettings {
        mute: MuteState::MicMuted,
        ..plain_settings()
    };
    let mut rig = rig(settings, SAMPLE_RATE, 1);
    assert_eq!(rig.alerts_alone(6_000), 0);
    rig.order(Command::Unheard(IN_COMPANY));
    assert_eq!(rig.alerts_alone(1_400), 0);
    assert_eq!(rig.alerts_alone(200), 1);
}

/// F444, M4: microphone still closed, another channel is another cut.
#[test]
fn another_channel_rearms() {
    let mut rig = in_company(Activation::Voice);
    rig.order(mute(MuteState::MicMuted));
    assert_eq!(rig.alerts_alone(3_000), 1);
    rig.order(Command::ChannelChanged);
    assert_eq!(rig.alerts_alone(1_400), 0);
    assert_eq!(rig.alerts_alone(200), 1);
}

/// F443: the threshold set by the user applies to the closed microphone.
#[test]
fn the_threshold_applies_to_the_closed_microphone() {
    let mut rig = in_company(Activation::Voice);
    rig.order(mute(MuteState::MicMuted));
    let above = VoiceThreshold::from_dbfs(-3.0).unwrap();
    rig.order(Command::Threshold(above));
    assert_eq!(rig.alerts_alone(6_000), 0);
}

/// F443: the voice is judged after gain and noise reduction, not as the
/// microphone captures it.
#[test]
fn the_processed_sound_is_judged() {
    // -63 dBFS, under the threshold of -50.
    let faint = 0.001;
    let mut rig = in_company(Activation::Voice);
    rig.order(mute(MuteState::MicMuted));
    rig.speak(440.0, faint, 3_000);
    assert_eq!(*rig.unheard.borrow(), 0, "without gain");
    rig.order(Command::Gain(MicGain::from_db(20.0).unwrap()));
    rig.speak(440.0, faint, 3_000);
    assert_eq!(*rig.unheard.borrow(), 1, "with gain");

    let cases: [(&str, BuildStandard, u64); 2] = [
        ("kept", || Box::new(Scale(1.0)), 1),
        ("removed", || Box::new(Scale(0.001)), 0),
    ];
    for (what, reducer, alerts) in cases {
        let mut rig = in_company(Activation::Voice);
        rig.worker.capture.replace_noise_stage(stage_of(reducer));
        rig.order(mute(MuteState::MicMuted));
        assert_eq!(rig.alerts_alone(3_000), alerts, "voice {what}");
    }
}

/// "Standard" replaced by this reducer.
fn stage_of(reducer: BuildStandard) -> NoiseStage {
    NoiseStage::with(
        NoiseReduction::Standard,
        reducer,
        #[cfg(feature = "deepfilter")]
        crate::audio::denoise::fakes::failing().build,
        #[cfg(feature = "deepfilter")]
        crate::audio::denoise::REPLY_TIMEOUT,
    )
}

/// F444: a cut announced then abandoned (T156) lifts nothing: key released,
/// it does not give the alert again.
#[test]
fn an_abandoned_announcement_does_not_rearm() {
    let mut rig = in_company(Activation::PushToTalk);
    assert_eq!(rig.alerts_alone(3_000), 1);
    let ticket = rig.keys.cuts().announce();
    assert_eq!(rig.alerts_alone(500), 0);
    drop(ticket);
    assert_eq!(rig.alerts_alone(3_000), 0);
}

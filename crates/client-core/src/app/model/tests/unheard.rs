//! "Nobody hears you" (F442, F444 to F446): in which cases the alert is
//! shown and played, what takes it off the screen, and its settings. The
//! audio chain's own part (what counts as a lost voice, once per cut) is
//! tested with it; here, what the model tells it and does of its alert.

use std::time::Duration;

use disvoice_protocol::{ServerMessage, ServerMute, SpeakingState, Status, VoiceLeaveReason};

use super::storage::{TestClock, advance};
use super::voice::{A, two_servers};
use super::{BOB, Harness, ME, SALON, channel, user};
use crate::app::audio_prefs::AudioPrefs;
use crate::app::command::Command;
use crate::app::intent::{CueIntent, Intent, UnheardIntent};
use crate::app::view::{AudioView, ModalView, SettingsView};
use crate::audio::{
    Activation, Company, CueCategory, CueKind, MicTestPhase, Toggle, UnheardSettings,
};
use crate::state::MicLock;

/// Me in the voice channel of a server where Bob already is, clock stopped.
fn with_bob() -> Harness {
    let mut harness = two_servers();
    harness.model.storage.clock = std::sync::Arc::new(TestClock::stopped());
    harness.intent(Intent::JoinVoice(channel(SALON)));
    harness.message(
        A,
        ServerMessage::VoiceJoined {
            user_id: user(ME),
            channel_id: channel(SALON),
            server_mute: ServerMute::Unmuted,
            self_voice: disvoice_protocol::SelfVoice::Open,
            speech: disvoice_protocol::SpeechRight::Allowed,
            reason: disvoice_protocol::VoiceJoinReason::Joined,
        },
    );
    harness
}

fn with_bob_muted() -> Harness {
    let mut harness = with_bob();
    harness.intent(Intent::ToggleMic);
    harness
}

pub(super) fn with_bob_on_push_to_talk() -> Harness {
    let mut harness = with_bob();
    harness.intent(Intent::SetActivation(Activation::PushToTalk));
    harness
}

fn admin_mute(harness: &mut Harness, state: ServerMute) {
    harness.message(
        A,
        ServerMessage::ServerMuteChanged {
            user_id: user(ME),
            state,
        },
    );
}

fn speaking(harness: &mut Harness, state: SpeakingState) {
    harness.model.speaking_changed(state, &harness.states);
    harness.model.settle_unheard(&harness.states);
}

/// The audio chain's alert, then what the engine does; true if the sound is
/// played. It is the only effect: nothing for a server (F447).
pub(super) fn alert(harness: &mut Harness) -> bool {
    let commands = harness.model.unheard(&harness.states);
    harness.model.settle_unheard(&harness.states);
    match commands.as_slice() {
        [] => false,
        [Command::Cue(CueKind::Unheard)] => true,
        other => panic!("only the sound expected, got {other:?}"),
    }
}

fn shown(harness: &Harness) -> bool {
    harness.view().controls.unheard.is_some()
}

fn watched(harness: &Harness) -> UnheardSettings {
    harness
        .model
        .audio_plan(&harness.states)
        .expect("plan")
        .unheard
}

fn audio(harness: &Harness) -> AudioView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Audio(audio) => *audio,
            other => panic!("audio tab expected, got {other:?}"),
        },
        other => panic!("settings expected, got {other:?}"),
    }
}

/// F442, F445: muted by me, by an admin, or key not pressed: same sound,
/// same text. Muted by an admin, the button stays inactive and blinks.
#[test]
fn the_three_cases_alert_alike() {
    let mut by_admin = with_bob();
    admin_mute(&mut by_admin, ServerMute::Muted);
    let cases = [
        ("me", with_bob_muted()),
        ("admin", by_admin),
        ("key", with_bob_on_push_to_talk()),
    ];
    for (case, mut harness) in cases {
        assert!(!shown(&harness), "{case}");
        assert_eq!(watched(&harness).company, Company::Accompanied, "{case}");
        assert!(alert(&mut harness), "{case}: sound");
        let controls = harness.view().controls;
        let view = controls.unheard.expect("alert shown");
        assert_eq!(view.text, "On ne vous entend pas", "{case}");
        assert!(view.lit, "{case}");
        assert_eq!(controls.mic_lock == Some(MicLock::Admin), case == "admin");
    }
}

/// F442: microphone open, headset muted (even muted by an admin too), alone,
/// out of voice, during the microphone test: an alert that comes late shows
/// and plays nothing.
#[test]
fn a_late_alert_does_nothing_once_its_cause_is_gone() {
    let refused = |mut harness: Harness, case: &str| {
        assert!(!alert(&mut harness), "{case}: sound");
        assert!(!shown(&harness), "{case}: shown");
    };
    refused(with_bob(), "open");

    let mut deafened = with_bob_muted();
    deafened.intent(Intent::ToggleDeafen);
    refused(deafened, "deafened");
    let mut deafened = with_bob();
    admin_mute(&mut deafened, ServerMute::Muted);
    deafened.intent(Intent::ToggleDeafen);
    refused(deafened, "deafened and muted by an admin");

    let mut alone = with_bob_muted();
    bob_leaves(&mut alone);
    assert_eq!(watched(&alone).company, Company::Alone);
    refused(alone, "alone");

    let mut left = with_bob_muted();
    left.intent(Intent::LeaveVoice);
    assert_eq!(left.model.audio_plan(&left.states), None);
    refused(left, "out of voice");

    let mut testing = with_bob_muted();
    testing.model.mic_test_changed(MicTestPhase::Recording);
    refused(testing, "microphone test");

    let mut talking = with_bob_on_push_to_talk();
    speaking(&mut talking, SpeakingState::Speaking);
    refused(talking, "key pressed");
}

fn bob_leaves(harness: &mut Harness) {
    harness.message(
        A,
        ServerMessage::VoiceLeft {
            user_id: user(BOB),
            channel_id: channel(SALON),
            reason: VoiceLeaveReason::Left,
        },
    );
}

/// F445: lit then unlit every half second, gone at 5 seconds.
#[test]
fn the_button_blinks_for_five_seconds() {
    let mut harness = with_bob_muted();
    assert_eq!(harness.model.unheard_changes_in(), None);
    alert(&mut harness);
    let mut lit = Vec::new();
    for _ in 0..10 {
        let step = harness.model.unheard_changes_in().expect("shown");
        assert_eq!(step, Duration::from_millis(500));
        lit.push(harness.view().controls.unheard.expect("shown").lit);
        advance(&mut harness, step - Duration::from_millis(1));
        harness.model.settle_unheard(&harness.states);
        assert!(shown(&harness));
        assert_eq!(
            harness.model.unheard_changes_in(),
            Some(Duration::from_millis(1))
        );
        advance(&mut harness, Duration::from_millis(1));
        harness.model.settle_unheard(&harness.states);
    }
    assert_eq!(lit, [true, false].repeat(5));
    assert!(!shown(&harness));
    assert_eq!(harness.model.unheard_changes_in(), None);
}

/// F445: gone as soon as the microphone is restored, by its button, by an
/// admin or by the push-to-talk key; muting again does not bring it back.
#[test]
fn a_restored_microphone_takes_the_alert_off() {
    let mut harness = with_bob_muted();
    alert(&mut harness);
    harness.intent(Intent::ToggleMic);
    assert!(!shown(&harness), "button");
    harness.intent(Intent::ToggleMic);
    assert!(!shown(&harness), "muted again");

    let mut harness = with_bob();
    admin_mute(&mut harness, ServerMute::Muted);
    alert(&mut harness);
    admin_mute(&mut harness, ServerMute::Unmuted);
    assert!(!shown(&harness), "admin");

    let mut harness = with_bob_on_push_to_talk();
    alert(&mut harness);
    speaking(&mut harness, SpeakingState::Speaking);
    assert!(!shown(&harness), "key");
    speaking(&mut harness, SpeakingState::Silent);
    assert!(!shown(&harness), "key released");
}

/// F444, F445: with push-to-talk, a mute lifted restores the microphone even
/// with the key not pressed, whatever closed it when the alert came.
#[test]
fn a_lifted_mute_takes_the_alert_off_with_push_to_talk() {
    let mut harness = with_bob_on_push_to_talk();
    alert(&mut harness);
    harness.intent(Intent::ToggleMic);
    assert!(shown(&harness), "another cause");
    harness.intent(Intent::ToggleMic);
    assert!(!shown(&harness), "button");

    admin_mute(&mut harness, ServerMute::Muted);
    alert(&mut harness);
    admin_mute(&mut harness, ServerMute::Unmuted);
    assert!(!shown(&harness), "admin");
}

/// F445: gone when I mute the headset, leave voice or am moved elsewhere. A
/// cause that adds up leaves it: nobody hears me any better.
#[test]
fn headset_departure_and_move_take_the_alert_off() {
    let mut harness = with_bob_muted();
    alert(&mut harness);
    admin_mute(&mut harness, ServerMute::Muted);
    assert!(shown(&harness), "another cause");
    harness.intent(Intent::ToggleDeafen);
    assert!(!shown(&harness), "headset");

    let mut harness = with_bob_muted();
    alert(&mut harness);
    harness.intent(Intent::LeaveVoice);
    assert!(!shown(&harness), "departure");

    let mut harness = with_bob_muted();
    alert(&mut harness);
    harness.message(
        A,
        ServerMessage::VoiceJoined {
            user_id: user(BOB),
            channel_id: channel(9),
            server_mute: ServerMute::Unmuted,
            self_voice: disvoice_protocol::SelfVoice::Open,
            speech: disvoice_protocol::SpeechRight::Allowed,
            reason: disvoice_protocol::VoiceJoinReason::Joined,
        },
    );
    harness.states.voice = Some((A, channel(9)));
    harness.model.settle_unheard(&harness.states);
    assert_eq!(watched(&harness).company, Company::Accompanied);
    assert!(!shown(&harness), "moved");
}

/// F446: sound switched off, its category, "Interface sounds" or "Do not
/// disturb": the button still blinks, without a sound.
#[test]
fn a_silenced_cue_leaves_the_blinking() {
    for action in [
        CueIntent::ToggleCue(CueKind::Unheard),
        CueIntent::ToggleCategory(CueCategory::MicAndHeadset),
        CueIntent::ToggleAll,
    ] {
        let mut harness = with_bob_muted();
        harness.intent(Intent::OpenSettings);
        harness.intent(Intent::Cues(action));
        assert!(!alert(&mut harness), "{action:?}");
        assert!(shown(&harness), "{action:?}");
    }
    let mut harness = with_bob_muted();
    harness.model.presence.chosen = Status::DoNotDisturb;
    assert!(!alert(&mut harness));
    assert!(shown(&harness));
}

/// F446: both boxes ticked at first. Alert unticked: nothing is watched,
/// neither sound nor blinking, the one in progress included.
#[test]
fn the_alert_box_turns_everything_off() {
    let mut harness = with_bob_muted();
    harness.intent(Intent::OpenSettings);
    let boxes = audio(&harness).unheard;
    assert_eq!(boxes.alert.label, "Alerte micro coupé");
    assert_eq!(boxes.push_to_talk.label, "Aussi en push-to-talk");
    assert!(boxes.alert.on && boxes.push_to_talk.on);
    assert!(boxes.alert.enabled && boxes.push_to_talk.enabled);
    assert_eq!(watched(&harness).alert, Toggle::On);
    assert_eq!(watched(&harness).push_to_talk, Toggle::On);

    alert(&mut harness);
    let commands = harness.intent(boxes.alert.intent);
    assert!(matches!(commands.as_slice(), [Command::SaveAudio(_)]));
    assert_eq!(watched(&harness).alert, Toggle::Off);
    assert!(!shown(&harness), "in progress");
    assert!(!alert(&mut harness));
    assert!(!shown(&harness));
    let boxes = audio(&harness).unheard;
    assert!(!boxes.alert.on);
    assert!(!boxes.push_to_talk.enabled, "greyed");
}

/// F446: "Also with push-to-talk" unticked leaves the two other cases.
#[test]
fn the_push_to_talk_box_leaves_the_other_cases() {
    let mut harness = with_bob_on_push_to_talk();
    harness.intent(Intent::OpenSettings);
    harness.intent(audio(&harness).unheard.push_to_talk.intent);
    let settings = watched(&harness);
    assert_eq!(settings.alert, Toggle::On);
    assert_eq!(settings.push_to_talk, Toggle::Off);
    assert!(!alert(&mut harness));
    assert!(!shown(&harness));
    harness.intent(Intent::ToggleMic);
    assert!(alert(&mut harness));
    assert!(shown(&harness));
}

/// F446: the boxes are kept from one launch to the next, whatever the
/// server.
#[test]
fn the_boxes_are_kept_across_launches() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::Unheard(UnheardIntent::TogglePushToTalk));
    let commands = harness.intent(Intent::Unheard(UnheardIntent::ToggleAlert));
    let [Command::SaveAudio(prefs)] = commands.as_slice() else {
        panic!("save expected");
    };
    let dir = tempfile::tempdir().unwrap();
    prefs.save(dir.path()).unwrap();
    let reloaded = AudioPrefs::load(dir.path()).unwrap();
    assert_eq!(reloaded.unheard.alert, Toggle::Off);
    assert_eq!(reloaded.unheard.push_to_talk, Toggle::Off);
    let fresh = AudioPrefs::load(&dir.path().join("none")).unwrap();
    assert_eq!(fresh.unheard.alert, Toggle::On);
    assert_eq!(fresh.unheard.push_to_talk, Toggle::On);
}

/// F446, F357: the sound has its switch and its "Listen" button in
/// "Microphone and headset".
#[test]
fn the_cue_is_listed_with_the_microphone_and_headset() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    let sounds = audio(&harness).sounds;
    let category = sounds
        .iter()
        .find(|view| view.category == CueCategory::MicAndHeadset)
        .expect("category shown");
    let row = category.cues.last().expect("sound listed");
    assert_eq!(row.kind, CueKind::Unheard);
    assert_eq!(row.label, "On ne vous entend pas");
    assert!(row.on);
    harness.intent(row.toggle.clone());
    let commands = harness.intent(row.listen.clone());
    assert!(matches!(
        commands.as_slice(),
        [Command::ListenCue(CueKind::Unheard)]
    ));
}

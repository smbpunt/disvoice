//! Voice, audio side: microphone and headset (F21), channel bitrate
//! (F26), per-server volumes (F24), microphone test while in voice (F127).

use disvoice_protocol::{Bitrate, ChannelKind, ServerMessage};

use super::voice::{A, B, two_servers};
use super::{BOB, Harness, ME, SALON, channel, open_card, slide, user};
use crate::app::command::Command;
use crate::app::intent::{Intent, SettingsTab, Slider};
use crate::app::view::{ModalView, SettingsView};
use crate::audio::{
    Company, CueKind, LevelDisplay, MicTestAction, MicTestPhase, MuteState, Toggle, UserVolume,
};

/// F21: the muted headset also mutes the microphone, and reopening it gives back the state
/// of the previous microphone.
#[test]
fn microphone_and_headphones() {
    let mut harness = two_servers();
    let mute = |harness: &Harness| harness.model.prefs.audio.mute;
    let commands = harness.intent(Intent::ToggleMic);
    assert!(matches!(
        commands.as_slice(),
        [Command::SaveAudio(_), Command::Cue(CueKind::MicMuted)]
    ));
    assert_eq!(mute(&harness), MuteState::MicMuted);
    harness.intent(Intent::ToggleDeafen);
    let controls = harness.view().controls;
    assert!(controls.deafened && controls.mic_muted);
    harness.intent(Intent::ToggleDeafen);
    assert_eq!(mute(&harness), MuteState::MicMuted);
    harness.intent(Intent::ToggleMic);
    harness.intent(Intent::ToggleDeafen);
    harness.intent(Intent::ToggleMic);
    assert_eq!(mute(&harness), MuteState::Open);
    let controls = harness.view().controls;
    assert!(!controls.deafened && !controls.mic_muted);
}

/// The audio chain only runs in voice (or during the microphone test),
/// at the channel's bitrate, updated when an admin changes it (F26).
#[test]
fn audio_follows_the_voice_channel_and_its_bitrate() {
    let mut harness = two_servers();
    assert_eq!(harness.model.audio_plan(&harness.states), None);
    harness.intent(Intent::JoinVoice(channel(SALON)));
    let plan = harness.model.audio_plan(&harness.states).expect("plan");
    assert_eq!(plan.bitrate, Bitrate::DEFAULT);
    let state = &harness.states.servers[&A];
    let mut channels = state.channels().to_vec();
    for info in &mut channels {
        if info.id == channel(SALON) {
            info.kind = ChannelKind::Voice {
                playback: disvoice_protocol::PlaybackPolicy::default(),
                share: disvoice_protocol::SharePolicy::Everyone,
                bitrate: Bitrate::from_kbps(96).unwrap(),
                webcam: disvoice_protocol::SharePolicy::Everyone,
            };
        }
    }
    let categories = state.categories().to_vec();
    harness.message(
        A,
        ServerMessage::LayoutChanged {
            categories,
            channels,
        },
    );
    let plan = harness.model.audio_plan(&harness.states).expect("plan");
    assert_eq!(plan.bitrate.kbps(), 96);
    harness.intent(Intent::LeaveVoice);
    assert_eq!(harness.model.audio_plan(&harness.states), None);
    harness.intent(Intent::OpenSettings);
    assert!(harness.model.audio_plan(&harness.states).is_some());
}

/// F442: a lost voice is only watched for in a voice channel, not while the
/// settings measure the microphone's level.
#[test]
fn the_closed_microphone_is_watched_in_voice_only() {
    let mut harness = two_servers();
    harness.intent(Intent::OpenSettings);
    let plan = harness.model.audio_plan(&harness.states).expect("plan");
    assert_eq!(plan.unheard.company, Company::Alone);
    assert_eq!(plan.channel, None);
    harness.intent(Intent::Cancel);
    harness.intent(Intent::JoinVoice(channel(SALON)));
    let plan = harness.model.audio_plan(&harness.states).expect("plan");
    assert_eq!(plan.unheard.company, Company::Accompanied);
    assert_eq!(plan.unheard.alert, Toggle::On);
    assert_eq!(plan.unheard.push_to_talk, Toggle::On);
    assert_eq!(plan.channel, Some((A, channel(SALON))));
}

/// F20: in voice, the level is only measured for the audio tab.
#[test]
fn the_level_is_shown_on_the_audio_tab_only() {
    let mut harness = two_servers();
    harness.intent(Intent::JoinVoice(channel(SALON)));
    let shown = |harness: &Harness| {
        let plan = harness.model.audio_plan(&harness.states);
        plan.expect("plan").level
    };
    assert_eq!(shown(&harness), LevelDisplay::Hidden);
    harness.intent(Intent::OpenSettings);
    assert_eq!(shown(&harness), LevelDisplay::Shown);
    harness.intent(Intent::Cancel);
    assert_eq!(shown(&harness), LevelDisplay::Hidden);
}

/// F24: volume set on a participant's card, specific to their server.
#[test]
fn user_volume_is_kept_per_server() {
    let mut harness = two_servers();
    harness.intent(open_card(BOB));
    let Some(ModalView::MemberCard(card)) = harness.view().modal else {
        panic!("fiche attendue");
    };
    assert_eq!(card.nickname, "bob");
    let slider = Slider::UserVolume(user(BOB));
    assert_eq!(card.volume.expect("volume").value, "100 %");
    let commands = harness.click(slider, 250);
    assert!(matches!(commands.as_slice(), [Command::SaveAudio(_)]));
    harness.intent(slide(slider, 300));
    let a = harness.model.slot(A).unwrap().saved.address.clone();
    let b = harness.model.slot(B).unwrap().saved.address.clone();
    assert_eq!(harness.model.prefs.volume(&a, user(BOB)).percent(), 60);
    assert_eq!(
        harness.model.prefs.volume(&b, user(BOB)),
        UserVolume::NORMAL
    );
    harness.intent(Intent::Cancel);

    harness.intent(Intent::JoinVoice(channel(SALON)));
    let plan = harness.model.audio_plan(&harness.states).expect("plan");
    assert_eq!(plan.settings.user_volumes[&user(BOB)].percent(), 60);
    harness.intent(Intent::SelectServer(B));
    harness.intent(Intent::JoinVoice(channel(SALON)));
    let plan = harness.model.audio_plan(&harness.states).expect("plan");
    assert!(plan.settings.user_volumes.is_empty());
    // One's own card has no volume.
    harness.intent(super::member_card::open_on(B, ME));
    let Some(ModalView::MemberCard(card)) = harness.view().modal else {
        panic!("fiche attendue");
    };
    assert!(card.volume.is_none());
}

fn cancels_the_mic_test(commands: &[Command]) -> bool {
    commands
        .iter()
        .any(|command| matches!(command, Command::MicTest(MicTestAction::Cancel)))
}

fn mic_test_intent(harness: &Harness) -> Intent {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Audio(audio) => audio.mic_test.intent,
            other => panic!("audio tab expected, got {other:?}"),
        },
        other => panic!("settings expected, got {other:?}"),
    }
}

/// F127: in voice, the audio chain continues after the settings; leaving
/// the audio tab (closing or another tab) therefore stops the test, and the
/// button follows the actual step published by the chain.
#[test]
fn leaving_the_audio_tab_stops_the_mic_test_while_in_voice() {
    let mut harness = two_servers();
    harness.intent(Intent::JoinVoice(channel(SALON)));
    harness.intent(Intent::OpenSettings);
    // Without a test in progress, nothing to stop.
    harness.intent(Intent::ShowSettingsTab(SettingsTab::About));
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Audio));
    harness.intent(Intent::StartMicTest);
    harness.model.mic_test_changed(MicTestPhase::Recording);
    assert!(cancels_the_mic_test(&harness.intent(Intent::Cancel)));
    assert!(harness.view().modal.is_none());
    assert!(harness.model.audio_plan(&harness.states).is_some(), "vocal");

    // Reopened before the chain has published the end: the actual step.
    harness.intent(Intent::OpenSettings);
    assert_eq!(mic_test_intent(&harness), Intent::StopMicTest);
    harness.model.mic_test_changed(MicTestPhase::Idle);
    assert_eq!(mic_test_intent(&harness), Intent::StartMicTest);

    harness.model.mic_test_changed(MicTestPhase::Playing);
    let commands = harness.intent(Intent::ShowSettingsTab(SettingsTab::Profile));
    assert!(cancels_the_mic_test(&commands));
    harness.model.mic_test_changed(MicTestPhase::Idle);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Audio));
    assert!(!cancels_the_mic_test(&harness.intent(Intent::Cancel)));
}

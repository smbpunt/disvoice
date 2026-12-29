//! What the icon near the clock, its menu and the badge show (F351, F352,
//! F354), from the state of the model.

use disvoice_protocol::{
    MentionSet, MentionedUsers, SelfVoice, ServerMessage, ServerMute, SpeakingState, Status,
};

use super::desktop::{SERVER, connected, join_voice};
use super::{BOB, DISCUSSION, Harness, ME, SALON, channel, message, user};
use crate::app::command::Command;
use crate::app::intent::{DesktopIntent, Intent, SettingsTab};
use crate::audio::CueKind;
use crate::desktop::{Badge, TrayAction, TrayVoice};

/// The image of the icon now.
fn voice(harness: &Harness) -> TrayVoice {
    harness.model.desktop_shown(&harness.states).voice
}

fn badge(harness: &Harness) -> Badge {
    harness.model.desktop_shown(&harness.states).badge
}

/// F351: in voice, the icon follows the microphone and the sound; out of
/// voice, it stays Disvoice's own, both muted or not.
#[test]
fn the_icon_shows_what_is_muted_in_voice_only() {
    let mut harness = connected();
    assert_eq!(voice(&harness), TrayVoice::OutOfVoice);
    harness.intent(Intent::ToggleMic);
    assert_eq!(voice(&harness), TrayVoice::OutOfVoice, "microphone muted");
    harness.intent(Intent::ToggleDeafen);
    assert_eq!(voice(&harness), TrayVoice::OutOfVoice, "sound muted");
    // Kept from before the call (F21), they show as soon as I join.
    join_voice(&mut harness, ServerMute::Unmuted);
    assert_eq!(voice(&harness), TrayVoice::SoundMuted);
    harness.intent(Intent::ToggleDeafen);
    assert_eq!(voice(&harness), TrayVoice::MicMuted);
    harness.intent(Intent::ToggleMic);
    assert_eq!(voice(&harness), TrayVoice::InVoice);
}

/// F354: unreads and mentions change the badge, never the icon, out of
/// voice as in voice.
#[test]
fn unreads_change_the_badge_and_not_the_icon() {
    for (in_voice, image) in [(false, TrayVoice::OutOfVoice), (true, TrayVoice::InVoice)] {
        let mut harness = connected();
        if in_voice {
            join_voice(&mut harness, ServerMute::Unmuted);
        }
        // The welcome leaves two unreads in "discussion".
        assert_eq!((badge(&harness), voice(&harness)), (Badge::Dot, image));
        let mut mention = message(40, DISCUSSION, BOB);
        mention.mentions = MentionSet::Users {
            users: MentionedUsers::new(vec![user(ME)]).unwrap(),
        };
        harness.message(SERVER, ServerMessage::MessageCreated { message: mention });
        assert_eq!((badge(&harness), voice(&harness)), (Badge::Count(1), image));
        harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
        assert_eq!((badge(&harness), voice(&harness)), (Badge::Nothing, image));
    }
}

/// F351: in voice, the icon lights up while my own speaking indicator in
/// the channel does, and only mine; a muted microphone wins over it.
#[test]
fn the_icon_lights_up_while_i_speak() {
    let mut harness = connected();
    join_voice(&mut harness, ServerMute::Unmuted);
    let speaks = |harness: &mut Harness, who, state| {
        harness.message(
            SERVER,
            ServerMessage::SpeakingChanged {
                user_id: user(who),
                channel_id: channel(SALON),
                state,
            },
        );
    };
    speaks(&mut harness, BOB, SpeakingState::Speaking);
    assert_eq!(voice(&harness), TrayVoice::InVoice, "someone else speaks");
    speaks(&mut harness, ME, SpeakingState::Speaking);
    assert_eq!(voice(&harness), TrayVoice::Speaking);
    harness.intent(Intent::ToggleMic);
    assert_eq!(voice(&harness), TrayVoice::MicMuted);
    harness.intent(Intent::ToggleMic);
    assert_eq!(voice(&harness), TrayVoice::Speaking);
    speaks(&mut harness, ME, SpeakingState::Silent);
    assert_eq!(voice(&harness), TrayVoice::InVoice);
}

/// F352: an entry of the menu does what its button does, even behind a
/// panel of the window that would refuse the button's action.
#[test]
fn the_menu_acts_behind_an_open_panel() {
    let mut harness = connected();
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance));
    let tray = |action| Intent::Desktop(DesktopIntent::Tray(action));
    // The sounds of the buttons too (F137).
    let muted = harness.intent(tray(TrayAction::ToggleMic));
    assert_eq!(harness.model.self_voice(), SelfVoice::Muted);
    assert_eq!(cues(&muted), [CueKind::MicMuted]);
    let deafened = harness.intent(tray(TrayAction::ToggleDeafen));
    assert_eq!(harness.model.self_voice(), SelfVoice::Deafened);
    assert_eq!(cues(&deafened), [CueKind::Deafened]);
    for status in [Status::Invisible, Status::DoNotDisturb] {
        // A status has no sound of its own.
        assert!(cues(&harness.intent(tray(TrayAction::Status(status)))).is_empty());
        assert_eq!(checked(&harness), [TrayAction::Status(status)]);
    }
    // In "Do not disturb", the buttons' sounds are silent, as from the
    // window.
    assert!(cues(&harness.intent(tray(TrayAction::ToggleDeafen))).is_empty());
    assert!(harness.intent(tray(TrayAction::Quit)).is_empty());
    assert!(harness.model.quitting());
}

fn cues(commands: &[Command]) -> Vec<CueKind> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Cue(kind) => Some(*kind),
            _ => None,
        })
        .collect()
}

fn checked(harness: &Harness) -> Vec<TrayAction> {
    harness
        .model
        .desktop_shown(&harness.states)
        .menu
        .entries()
        .filter(|entry| entry.checked)
        .map(|entry| entry.action)
        .collect()
}

/// F352: muted by an admin, the icon shows a muted microphone and its
/// menu entry cannot be chosen; my status is checked.
#[test]
fn the_menu_greys_the_microphone_muted_by_an_admin() {
    let mut harness = connected();
    join_voice(&mut harness, ServerMute::Muted);
    harness.intent(Intent::Profile(
        crate::app::intent::ProfileIntent::ChooseStatus(Status::Away),
    ));
    let shown = harness.model.desktop_shown(&harness.states);
    assert_eq!(shown.voice, TrayVoice::MicMuted);
    let mic = shown
        .menu
        .entries()
        .find(|entry| entry.action == TrayAction::ToggleMic)
        .expect("microphone entry");
    assert!(!mic.enabled);
    // My own microphone is open: the entry keeps its word, greyed.
    assert_eq!(mic.label, "Couper le micro");
    let checked: Vec<_> = shown
        .menu
        .entries()
        .filter(|entry| entry.checked)
        .map(|entry| entry.action)
        .collect();
    assert_eq!(checked, [TrayAction::Status(Status::Away)]);
}

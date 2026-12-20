//! The window and the desktop integration (F324, F350 to F356): reading
//! only in the foreground, quitting, the icon and the badge, the settings
//! of the "Appearance" tab that touch the system.

use disvoice_protocol::{
    MentionSet, MentionedUsers, Role, SelfVoice, ServerMessage, ServerMute, SpeakingState, Status,
    VoiceJoinReason,
};

use super::{ANNONCES, BOB, DISCUSSION, Harness, ME, SALON, channel, message, message_id, user};
use crate::app::command::{Command, DesktopCommand};
use crate::app::desktop::CloseAction;
use crate::app::intent::{DesktopIntent, Intent, SettingsTab};
use crate::app::interface_prefs::CloseToTray;
use crate::app::model::autostart::AutostartOutcome;
use crate::app::view::{DesktopSettingsView, ModalView, SettingsView};
use crate::audio::CueKind;
use crate::desktop::{AutostartError, Badge, LaunchOrigin, TrayAction, TrayVoice};
use crate::servers::{ServerEventKind, ServerId, VoiceStatus};

const SERVER: ServerId = ServerId(1);

/// Alice connected, on "annonces", on a system with the icon and the
/// launch at session start.
pub(super) fn connected() -> Harness {
    let mut harness = Harness::new();
    harness.model.set_desktop(true, true, LaunchOrigin::User);
    harness.connect(1, "Un", Role::Member);
    harness
}

pub(super) fn foreground(harness: &mut Harness, active: bool) -> Vec<Command> {
    harness.intent(Intent::Desktop(DesktopIntent::Foreground(active)))
}

/// What the system says of the registration, after a reading alone.
pub(super) fn system_says(harness: &mut Harness, reading: Result<bool, AutostartError>) {
    harness.model.autostart_done(AutostartOutcome {
        reading,
        refused: None,
    });
}

fn annonces_unread(harness: &Harness) -> Option<String> {
    harness.server_view().groups[0].channels[0].unread.clone()
}

fn marks_read(commands: &[Command]) -> Vec<u64> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::MarkRead { message, .. } => Some(message.get()),
            _ => None,
        })
        .collect()
}

/// Alice in the voice room, as the server confirms it.
fn join_voice(harness: &mut Harness, server_mute: ServerMute) {
    harness.intent(Intent::JoinVoice(channel(SALON)));
    harness.message(
        SERVER,
        ServerMessage::VoiceJoined {
            user_id: user(ME),
            channel_id: channel(SALON),
            server_mute,
            self_voice: SelfVoice::Open,
            reason: VoiceJoinReason::Joined,
        },
    );
    harness.event(
        SERVER,
        ServerEventKind::Voice(VoiceStatus::Connected(channel(SALON))),
    );
}

/// F324: window hidden or behind another one, the displayed place is not
/// marked read and the message stays unread; back in the foreground, it
/// is marked read.
#[test]
fn a_place_is_read_only_with_the_window_in_the_foreground() {
    let mut harness = connected();
    assert!(foreground(&mut harness, false).is_empty());
    let arrived = harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: message(30, ANNONCES, BOB),
        },
    );
    assert!(marks_read(&arrived).is_empty());
    assert_eq!(annonces_unread(&harness).as_deref(), Some("1"));
    // Displaying it again from the background does not read it either.
    let shown = harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    assert!(marks_read(&shown).is_empty());
    let back = foreground(&mut harness, true);
    assert_eq!(marks_read(&back), [message_id(30).get()]);
    assert_eq!(annonces_unread(&harness), None);
    // In the foreground, a new message is read at once.
    let live = harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: message(31, ANNONCES, BOB),
        },
    );
    assert_eq!(marks_read(&live), [message_id(31).get()]);
}

/// F324: the report of the window's state closes no menu.
#[test]
fn the_window_state_closes_no_menu() {
    let mut harness = connected();
    harness.intent(Intent::ToggleServerMenu);
    foreground(&mut harness, false);
    foreground(&mut harness, true);
    assert!(harness.server_view().menu.is_some());
}

/// F356: "Quit" leaves the voice and ends the engine, once.
#[test]
fn quitting_leaves_the_voice_then_disconnects() {
    let mut harness = connected();
    join_voice(&mut harness, ServerMute::Unmuted);
    let commands = harness.intent(Intent::Quit);
    assert!(matches!(commands.as_slice(), [Command::LeaveVoice]));
    assert!(harness.model.quitting());
    assert!(harness.intent(Intent::Quit).is_empty());
    assert!(!harness.view().desktop.quit);
    harness.model.quit_done();
    assert!(harness.view().desktop.quit);
}

/// F356: out of voice, "Quit" goes through even with a panel open.
#[test]
fn quitting_out_of_voice_goes_through_a_panel() {
    let mut harness = connected();
    harness.intent(Intent::OpenSettings);
    assert!(harness.intent(Intent::Quit).is_empty());
    assert!(harness.model.quitting());
}

/// F350, A5: the close button hides with the box checked and the icon;
/// unchecked, or without the icon, it quits.
#[test]
fn the_close_button_follows_the_box_and_the_icon() {
    let mut harness = connected();
    assert_eq!(harness.view().desktop.close, CloseAction::Hide);
    let saved = harness.intent(Intent::Desktop(DesktopIntent::ToggleCloseToTray));
    assert!(matches!(
        saved.as_slice(),
        [Command::SaveInterface(prefs)] if prefs.close_to_tray == CloseToTray::Off
    ));
    assert_eq!(harness.view().desktop.close, CloseAction::Quit);
    let mut bare = Harness::new();
    bare.model.set_desktop(false, false, LaunchOrigin::User);
    assert_eq!(bare.view().desktop.close, CloseAction::Quit);
    // Greyed, the box changes nothing.
    assert!(
        bare.intent(Intent::Desktop(DesktopIntent::ToggleCloseToTray))
            .is_empty()
    );
}

pub(super) fn open_appearance(harness: &mut Harness) -> Vec<Command> {
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance))
}

pub(super) fn settings(harness: &Harness) -> DesktopSettingsView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Appearance(view) => view.desktop,
            other => panic!("appearance tab expected, got {other:?}"),
        },
        other => panic!("settings page expected, got {other:?}"),
    }
}

/// F355, A4: the box shows what the system says, read when the tab
/// opens; "Start minimized" is greyed without it.
#[test]
fn the_autostart_box_follows_the_system() {
    let mut harness = connected();
    let opened = open_appearance(&mut harness);
    assert!(matches!(
        opened.as_slice(),
        [Command::Desktop(DesktopCommand::ReadAutostart)]
    ));
    // Not read yet: greyed.
    assert!(!settings(&harness).autostart.enabled);
    system_says(&mut harness, Ok(false));
    let read = settings(&harness);
    assert!(read.autostart.enabled && !read.autostart.on);
    assert!(!read.start_minimized.enabled);
    let set = harness.intent(Intent::Desktop(DesktopIntent::ToggleAutostart));
    assert!(matches!(
        set.as_slice(),
        [Command::Desktop(DesktopCommand::SetAutostart(true))]
    ));
    assert!(settings(&harness).autostart.on);
    assert!(settings(&harness).start_minimized.enabled);
    // Removed from the system's settings: the box follows at the next
    // reading, on the return to the foreground.
    foreground(&mut harness, false);
    let back = foreground(&mut harness, true);
    assert!(
        back.iter()
            .any(|command| matches!(command, Command::Desktop(DesktopCommand::ReadAutostart)))
    );
    system_says(&mut harness, Ok(false));
    assert!(!settings(&harness).autostart.on);
    assert!(!settings(&harness).start_minimized.enabled);
    assert!(
        harness
            .intent(Intent::Desktop(DesktopIntent::ToggleStartMinimized))
            .is_empty()
    );
}

/// F129 extended, F355: without the icon, "The close button…" and "Start
/// minimized" are greyed with their note; without the launch at session
/// start, its box too, and nothing is read.
#[test]
fn unavailable_settings_are_greyed_with_a_note() {
    let mut harness = Harness::new();
    harness.model.set_desktop(false, false, LaunchOrigin::User);
    harness.connect(1, "Un", Role::Member);
    assert!(open_appearance(&mut harness).is_empty());
    let shown = settings(&harness);
    for toggle in [
        &shown.close_to_tray,
        &shown.autostart,
        &shown.start_minimized,
    ] {
        assert!(!toggle.enabled, "{}", toggle.label);
        assert_eq!(toggle.note.as_deref(), Some("Indisponible sur ce système."));
    }
    // With the launch at session start but no icon, "Start minimized"
    // stays greyed.
    let mut no_icon = Harness::new();
    no_icon.model.set_desktop(false, true, LaunchOrigin::User);
    system_says(&mut no_icon, Ok(true));
    no_icon.connect(1, "Un", Role::Member);
    open_appearance(&mut no_icon);
    let shown = settings(&no_icon);
    assert!(shown.autostart.enabled && shown.autostart.on);
    assert!(!shown.start_minimized.enabled);
}

/// F355: launched by the session with "Start minimized" checked, the
/// window is not shown.
#[test]
fn a_minimized_session_launch_hides_the_window() {
    let mut harness = Harness::new();
    harness.model.set_desktop(true, true, LaunchOrigin::Session);
    assert!(harness.view().desktop.show_at_launch);
    system_says(&mut harness, Ok(true));
    harness.intent(Intent::Desktop(DesktopIntent::ToggleStartMinimized));
    assert!(!harness.view().desktop.show_at_launch);
}

/// F351, F354: the icon follows my voice state and the badge, the dot
/// with it.
#[test]
fn the_icon_and_the_badge_follow_the_model() {
    let mut harness = connected();
    // The welcome leaves two unreads in "discussion".
    let shown = harness.model.desktop_shown(&harness.states);
    assert_eq!(shown.look.voice, TrayVoice::OutOfVoice);
    assert_eq!(shown.badge, Badge::Dot);
    assert!(shown.look.dot);
    let mut mention = message(40, DISCUSSION, BOB);
    mention.mentions = MentionSet::Users {
        users: MentionedUsers::new(vec![user(ME)]).unwrap(),
    };
    harness.message(SERVER, ServerMessage::MessageCreated { message: mention });
    join_voice(&mut harness, ServerMute::Unmuted);
    let shown = harness.model.desktop_shown(&harness.states);
    assert_eq!(shown.badge, Badge::Count(1));
    assert_eq!(shown.look.voice, TrayVoice::InVoice);
    harness.intent(Intent::ToggleMic);
    let voice = |harness: &Harness| harness.model.desktop_shown(&harness.states).look.voice;
    assert_eq!(voice(&harness), TrayVoice::MicMuted);
    harness.intent(Intent::ToggleDeafen);
    assert_eq!(voice(&harness), TrayVoice::SoundMuted);
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    let shown = harness.model.desktop_shown(&harness.states);
    assert_eq!(shown.badge, Badge::Nothing);
    assert!(!shown.look.dot);
}

/// F351: in voice, the icon lights up while my own speaking indicator in
/// the channel does, and only mine; a muted microphone wins over it.
#[test]
fn the_icon_lights_up_while_i_speak() {
    let mut harness = connected();
    join_voice(&mut harness, ServerMute::Unmuted);
    let voice = |harness: &Harness| harness.model.desktop_shown(&harness.states).look.voice;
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
    assert_eq!(shown.look.voice, TrayVoice::MicMuted);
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

//! Priority speaker key in the model (F431, F432, F441, F445): its row of
//! the "Shortcuts" tab, whether it may open the microphone, and what the
//! voice's server is told.

use disvoice_protocol::{
    ClientMessage, PriorityRequest, PriorityState, Role, ServerMessage, SpeakingState,
};

use super::{Harness, ME, SALON, channel, user};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{Intent, KeyPress, Modifiers, SettingsTab};
use crate::app::view::{ModalView, SettingsView, ShortcutRowView};
use crate::audio::{Activation, MouseButton, PriorityRight, PriorityVoice};
use crate::input::{InputBinding, InputError, KeyName, ShortcutLine};
use crate::servers::ServerId;

const LINE: ShortcutLine = ShortcutLine::PrioritySpeaker;
const ON: PriorityVoice = PriorityVoice::On { press: 1 };

fn rows(harness: &Harness) -> Vec<ShortcutRowView> {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Shortcuts(shortcuts) => shortcuts.rows,
            other => panic!("shortcuts tab expected, got {other:?}"),
        },
        other => panic!("settings expected, got {other:?}"),
    }
}

fn row(harness: &Harness) -> Option<ShortcutRowView> {
    rows(harness).into_iter().find(|row| row.line == LINE)
}

fn open_shortcuts(harness: &mut Harness) {
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Shortcuts));
}

fn key(name: &str) -> InputBinding {
    InputBinding::Key(KeyName::new(name).unwrap())
}

fn press(name: &str) -> Intent {
    Intent::CaptureKey(KeyPress {
        key: name.to_owned(),
        modifiers: Modifiers::NONE,
    })
}

fn role(harness: &mut Harness, server: u32, role: Role) {
    let user_id = user(ME);
    harness.message(
        ServerId(server),
        ServerMessage::RoleChanged { user_id, role },
    );
}

fn right(harness: &Harness) -> PriorityRight {
    let plan = harness.model.audio_plan(&harness.states);
    plan.expect("in voice").priority_right
}

/// What the chain says of the key, and the request it leads to.
fn asked(harness: &mut Harness, voice: PriorityVoice) -> Option<(ServerId, PriorityState)> {
    let commands = harness.model.priority_voice_changed(voice, &harness.states);
    match commands.as_slice() {
        [] => None,
        [
            Command::Request {
                server,
                message: ClientMessage::Priority(PriorityRequest::SetPrioritySpeaker { state }),
                purpose: Purpose::PrioritySpeaker,
            },
        ] => Some((*server, *state)),
        other => panic!("one request at most, got {other:?}"),
    }
}

/// F432: under push-to-talk, only for an admin of one of the servers, shown
/// or not; the role lost, the key is kept.
#[test]
fn the_row_is_for_admins_and_its_key_is_kept() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect_in_background(2, "Deux", Role::Member);
    open_shortcuts(&mut harness);
    assert_eq!(row(&harness), None);

    role(&mut harness, 2, Role::Admin);
    let lines: Vec<_> = rows(&harness).iter().map(|row| row.line).collect();
    assert_eq!(lines, ShortcutLine::ALL);
    assert_eq!(row(&harness).unwrap().shortcut, "Aucune");
    harness.intent(Intent::EditShortcut(LINE));
    assert!(row(&harness).unwrap().capturing);
    harness.intent(press("f15"));
    assert_eq!(row(&harness).unwrap().shortcut, "F15");

    role(&mut harness, 2, Role::Member);
    assert_eq!(row(&harness), None);
    assert_eq!(harness.model.prefs.priority_speaker, Some(key("f15")));
}

/// F100, F432: a combination is refused, a mouse button or a lone modifier
/// accepted; "Clear" removes the key.
#[test]
fn the_key_is_captured_like_the_push_to_talk_one() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Admin);
    open_shortcuts(&mut harness);
    harness.intent(Intent::EditShortcut(LINE));
    let control = crate::app::intent::ModifierKey::Control;
    harness.intent(Intent::CaptureKey(KeyPress {
        key: "a".to_owned(),
        modifiers: Modifiers::from_keys([control]),
    }));
    assert!(row(&harness).unwrap().error.is_some(), "combination");
    harness.intent(Intent::ModifiersChanged(Vec::new()));
    harness.intent(Intent::ModifiersChanged(vec![control]));
    harness.intent(Intent::ModifiersChanged(Vec::new()));
    assert_eq!(row(&harness).unwrap().shortcut, "Ctrl");
    harness.intent(Intent::EditShortcut(LINE));
    harness.intent(Intent::CaptureMouse(MouseButton::Back, Modifiers::NONE));
    assert_eq!(row(&harness).unwrap().shortcut, "Souris : précédent");
    assert_eq!(harness.model.prefs.push_to_talk, None);

    let commands = harness.intent(Intent::ClearShortcut(LINE));
    assert!(matches!(commands.as_slice(), [Command::SaveAudio(_)]));
    assert_eq!(harness.model.prefs.priority_speaker, None);
}

/// F145, F432: refused both ways with push-to-talk, and with a shortcut.
#[test]
fn a_key_already_taken_is_refused() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Admin);
    harness.model.prefs.push_to_talk = Some(key("f13"));
    open_shortcuts(&mut harness);
    let error = |harness: &Harness, line| {
        let row = rows(harness).into_iter().find(|row| row.line == line);
        row.and_then(|row| row.error)
    };
    harness.intent(Intent::EditShortcut(LINE));
    assert!(harness.intent(press("f13")).is_empty());
    assert_eq!(
        error(&harness, LINE).as_deref(),
        Some("Déjà utilisé par « Push-to-talk »")
    );
    assert!(harness.intent(press("m")).is_empty());
    assert_eq!(
        error(&harness, LINE).as_deref(),
        Some("Déjà utilisé par « Couper ou rétablir le micro »")
    );
    assert_eq!(harness.model.prefs.priority_speaker, None);
    harness.intent(press("f15"));

    let line = ShortcutLine::PushToTalk;
    harness.intent(Intent::EditShortcut(line));
    assert!(harness.intent(press("f15")).is_empty());
    assert_eq!(
        error(&harness, line).as_deref(),
        Some("Déjà utilisé par « Parole prioritaire »")
    );
    assert_eq!(harness.model.prefs.push_to_talk, Some(key("f13")));
}

/// F430: listened to in both activation modes, as soon as the chain runs; a
/// refusal is told in the tab without a push-to-talk banner.
#[test]
fn the_key_is_watched_in_both_modes() {
    let mut harness = Harness::new();
    harness.model.prefs.priority_speaker = Some(key("f15"));
    for activation in Activation::ALL {
        harness.model.prefs.audio.activation = activation;
        let wanted = harness.model.inputs_wanted(true).expect("followed");
        assert_eq!(wanted.list.priority_speaker, Some(key("f15")));
        assert_eq!(harness.model.inputs_wanted(false), None, "outside voice");
    }
    let list = harness.model.watch_request().unwrap().list;
    let refused = vec![(LINE, InputError::PermissionDenied)];
    harness.model.inputs_watched(&list, &refused);
    assert_eq!(harness.view().notice, None);
    let error = Some(InputError::PermissionDenied);
    assert_eq!(harness.model.shortcut_error, error);
}

/// F431: the right is that of the voice's server alone, and follows the role.
#[test]
fn the_right_is_that_of_the_server_of_the_voice() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect_in_background(2, "Deux", Role::Admin);
    harness.intent(Intent::JoinVoice(channel(SALON)));
    assert_eq!(right(&harness), PriorityRight::Denied, "admin elsewhere");
    assert_eq!(asked(&mut harness, ON), None);
    role(&mut harness, 1, Role::Admin);
    assert_eq!(right(&harness), PriorityRight::Granted);
    role(&mut harness, 1, Role::Member);
    assert_eq!(right(&harness), PriorityRight::Denied);

    // Microphone level of the settings, outside voice.
    harness.intent(Intent::LeaveVoice);
    role(&mut harness, 1, Role::Admin);
    harness.intent(Intent::OpenSettings);
    assert_eq!(right(&harness), PriorityRight::Denied);
}

/// F430, F441: the voice's server is told the start and the end; the end
/// only if it was asked for the start and has not ended it with my role.
#[test]
fn the_server_is_asked_for_the_start_and_the_end() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Admin);
    assert_eq!(asked(&mut harness, ON), None, "outside voice");
    harness.intent(Intent::JoinVoice(channel(SALON)));
    let off = PriorityVoice::Off;
    let server = ServerId(1);
    assert_eq!(asked(&mut harness, off), None, "nothing asked for");
    let start = Some((server, PriorityState::Priority));
    assert_eq!(asked(&mut harness, ON), start);
    let again = PriorityVoice::On { press: 2 };
    assert_eq!(asked(&mut harness, again), start);
    let end = Some((server, PriorityState::Normal));
    assert_eq!(asked(&mut harness, off), end);
    assert_eq!(asked(&mut harness, off), None);

    asked(&mut harness, ON);
    role(&mut harness, 1, Role::Member);
    assert_eq!(asked(&mut harness, off), None, "role lost");
}

/// F445: the speech the key announces takes the alert off the screen.
#[test]
fn the_key_takes_the_unheard_alert_off() {
    let mut harness = super::unheard::with_bob_on_push_to_talk();
    assert!(super::unheard::alert(&mut harness));
    assert!(harness.view().controls.unheard.is_some());
    // What the chain publishes when the key opens the microphone.
    let speaking = SpeakingState::Speaking;
    harness.model.speaking_changed(speaking, &harness.states);
    harness.model.settle_unheard(&harness.states);
    assert_eq!(harness.view().controls.unheard, None);
}

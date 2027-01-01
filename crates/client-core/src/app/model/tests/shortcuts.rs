//! Microphone and headset shortcuts (F143 to F145) and push-to-talk
//! key (F100): default values, input with modifiers,
//! "Clear", refusal of an already taken shortcut, what the listening follows, and
//! the press of a shortcut, which does what the button does.

use crate::state::MicLock;
use crate::state::Role;
use disvoice_protocol::{ServerMessage, ServerMute};

use super::{Harness, ME, SALON, channel, user};
use crate::app::command::Command;
use crate::app::intent::{Intent, KeyPress, ModifierKey, Modifiers, SettingsTab};
use crate::app::view::{ModalView, SettingsView, ShortcutRowView, ShortcutsView};
use crate::audio::{Activation, InputBinding, InputError, KeyName, MouseButton, MuteState};
use crate::input::{KeyboardStyle, Shortcut, ShortcutAction, ShortcutLine, Shortcuts, WatchList};
use crate::servers::ServerId;

use ModifierKey::{Alt, Control, Shift};

const MIC: ShortcutLine = ShortcutLine::Toggle(ShortcutAction::ToggleMic);
const DEAFEN: ShortcutLine = ShortcutLine::Toggle(ShortcutAction::ToggleDeafen);

fn shortcuts(harness: &Harness) -> ShortcutsView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Shortcuts(shortcuts) => shortcuts,
            other => panic!("shortcuts tab expected, got {other:?}"),
        },
        other => panic!("settings expected, got {other:?}"),
    }
}

/// Settings page open on the "Shortcuts" tab (F142).
fn open_shortcuts(harness: &mut Harness) {
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Shortcuts));
}

fn row(harness: &Harness, line: ShortcutLine) -> ShortcutRowView {
    shortcuts(harness)
        .rows
        .into_iter()
        .find(|row| row.line == line)
        .expect("displayed row")
}

fn press(key: &str, held: &[ModifierKey]) -> Intent {
    Intent::CaptureKey(KeyPress {
        key: key.to_owned(),
        modifiers: Modifiers::from_keys(held.iter().copied()),
    })
}

fn saved(commands: &[Command]) -> bool {
    matches!(commands, [Command::SaveAudio(_)])
}

fn label(shortcut: &Shortcut) -> String {
    shortcut.label(KeyboardStyle::current())
}

fn key(name: &str) -> InputBinding {
    InputBinding::Key(KeyName::new(name).unwrap())
}

/// F142 and F144: the rows of a member in order; microphone and headset have the
/// system's values, push-to-talk has no key.
#[test]
fn the_three_lines_start_with_the_system_defaults() {
    let mut harness = Harness::new();
    open_shortcuts(&mut harness);
    let view = shortcuts(&harness);
    let lines: Vec<_> = view.rows.iter().map(|row| row.line).collect();
    assert_eq!(lines, [ShortcutLine::PushToTalk, MIC, DEAFEN]);
    let defaults = Shortcuts::default();
    // Values of the system's keyboard style (`KeyboardStyle::current`,
    // checked apart): the test holds on Mac as on PC.
    let expected = match KeyboardStyle::current() {
        KeyboardStyle::Mac => ["⌘⇧M", "⌘⇧D"],
        KeyboardStyle::Pc => ["Ctrl+Maj+M", "Ctrl+Maj+D"],
    };
    assert_eq!(row(&harness, MIC).shortcut, expected[0]);
    assert_eq!(row(&harness, DEAFEN).shortcut, expected[1]);
    assert_eq!(
        defaults.mic.as_ref().map(label).as_deref(),
        Some(expected[0])
    );
    assert_eq!(row(&harness, ShortcutLine::PushToTalk).shortcut, "Aucune");
    assert!(
        view.rows
            .iter()
            .all(|row| !row.capturing && row.error.is_none())
    );
    assert_eq!(view.unavailable, None);
}

/// F143: "Edit" waits for a key with its modifiers, or a mouse
/// button with the modifiers held; the choice is
/// saved.
#[test]
fn a_shortcut_is_captured_with_its_modifiers() {
    let mut harness = Harness::new();
    open_shortcuts(&mut harness);
    harness.intent(Intent::EditShortcut(MIC));
    assert!(harness.view().captures_input());
    assert!(row(&harness, MIC).capturing);
    assert!(!row(&harness, DEAFEN).capturing);
    let commands = harness.intent(press("k", &[Control, Alt]));
    let [Command::SaveAudio(prefs)] = commands.as_slice() else {
        panic!("enregistrement attendu");
    };
    let chosen = Shortcut::new(key("k"), Modifiers::from_keys([Control, Alt])).unwrap();
    assert_eq!(prefs.shortcuts.mic, Some(chosen.clone()));
    assert!(!harness.view().captures_input());
    assert_eq!(row(&harness, MIC).shortcut, label(&chosen));

    // Mouse button: the modifiers held at the click, even
    // pressed before "Edit" (no `ModifiersChanged` received).
    harness.intent(Intent::EditShortcut(DEAFEN));
    assert!(saved(&harness.intent(Intent::CaptureMouse(
        MouseButton::Middle,
        Modifiers::from_keys([Shift])
    ))));
    let mouse = Shortcut::new(
        InputBinding::Mouse(MouseButton::Middle),
        Modifiers::from_keys([Shift]),
    )
    .unwrap();
    assert_eq!(harness.model.prefs.shortcuts.deafen, Some(mouse));

    // Esc cancels the input without changing anything.
    harness.intent(Intent::EditShortcut(MIC));
    assert!(harness.intent(press("escape", &[])).is_empty());
    assert!(!harness.view().captures_input());
    assert_eq!(row(&harness, MIC).shortcut, label(&chosen));
}

/// F143: a lone modifier is not a shortcut (the input
/// continues), nor are four modifiers; the left click never arrives
/// (`MouseButton` does not have it, see `input::shortcut`).
#[test]
fn a_lone_modifier_does_not_end_the_capture() {
    let mut harness = Harness::new();
    open_shortcuts(&mut harness);
    let before = harness.model.prefs.shortcuts.clone();
    harness.intent(Intent::EditShortcut(MIC));
    assert!(
        harness
            .intent(Intent::ModifiersChanged(vec![Control]))
            .is_empty()
    );
    assert!(harness.intent(Intent::ModifiersChanged(vec![])).is_empty());
    assert!(harness.intent(press("shift", &[Control])).is_empty());
    assert!(
        harness
            .intent(press("m", &[Control, Alt, Shift, ModifierKey::Command]))
            .is_empty()
    );
    assert!(row(&harness, MIC).capturing);
    assert_eq!(harness.model.prefs.shortcuts, before);
}

/// F145: a shortcut already taken by another row is refused with the
/// spec's text, both ways, including with the push-to-talk
/// key; the input continues.
#[test]
fn a_shortcut_taken_by_another_line_is_refused_both_ways() {
    let mut harness = Harness::new();
    harness.model.prefs.shortcuts = Shortcuts::defaults(KeyboardStyle::Pc);
    open_shortcuts(&mut harness);

    // Headset on the microphone's shortcut.
    harness.intent(Intent::EditShortcut(DEAFEN));
    assert!(harness.intent(press("m", &[Control, Shift])).is_empty());
    let refused = row(&harness, DEAFEN);
    assert!(refused.capturing);
    assert_eq!(
        refused.error.as_deref(),
        Some("Déjà utilisé par « Couper ou rétablir le micro »")
    );
    // Microphone on the headset's shortcut.
    harness.intent(Intent::EditShortcut(MIC));
    assert!(harness.intent(press("d", &[Control, Shift])).is_empty());
    assert_eq!(
        row(&harness, MIC).error.as_deref(),
        Some("Déjà utilisé par « Couper ou rétablir le son »")
    );
    harness.intent(Intent::Cancel);

    // Push-to-talk on F13, then microphone on F13, alone or with Ctrl: refused
    // (listening opens push-to-talk whatever the modifiers).
    harness.intent(Intent::EditShortcut(ShortcutLine::PushToTalk));
    assert!(saved(&harness.intent(press("f13", &[]))));
    harness.intent(Intent::EditShortcut(MIC));
    for held in [&[][..], &[Control]] {
        assert!(harness.intent(press("f13", held)).is_empty());
        assert_eq!(
            row(&harness, MIC).error.as_deref(),
            Some("Déjà utilisé par « Push-to-talk »"),
            "{held:?}"
        );
    }
    assert!(saved(&harness.intent(press("f12", &[Control]))));

    // Push-to-talk on M, taken by the microphone's Ctrl+Shift+M (same key,
    // other modifiers): refused.
    harness.intent(Intent::EditShortcut(MIC));
    assert!(saved(&harness.intent(press("m", &[Control, Shift]))));
    harness.intent(Intent::StartKeyCapture);
    assert!(harness.intent(press("m", &[])).is_empty());
    assert_eq!(
        row(&harness, ShortcutLine::PushToTalk).error.as_deref(),
        Some("Déjà utilisé par « Couper ou rétablir le micro »")
    );
    harness.intent(Intent::Cancel);
    open_shortcuts(&mut harness);

    // Headset on F14 alone, then push-to-talk on F14: refused, the key
    // stays F13.
    harness.intent(Intent::EditShortcut(DEAFEN));
    assert!(saved(&harness.intent(press("f14", &[]))));
    harness.intent(Intent::StartKeyCapture);
    assert!(harness.intent(press("f14", &[])).is_empty());
    let push_to_talk = row(&harness, ShortcutLine::PushToTalk);
    assert!(push_to_talk.capturing);
    assert_eq!(
        push_to_talk.error.as_deref(),
        Some("Déjà utilisé par « Couper ou rétablir le son »")
    );
    assert_eq!(harness.model.prefs.push_to_talk, Some(key("f13")));
}

/// F142: "Clear" removes the shortcut, which is no longer followed; it
/// stays so after a restart (see `audio_prefs`).
#[test]
fn a_cleared_shortcut_is_no_longer_watched() {
    let mut harness = Harness::new();
    open_shortcuts(&mut harness);
    let watched = |harness: &Harness| harness.model.watch_request().map(|request| request.list);
    let defaults = Shortcuts::default();
    assert_eq!(
        watched(&harness),
        Some(WatchList {
            push_to_talk: None,
            priority_speaker: None,
            mic: defaults.mic.clone(),
            deafen: defaults.deafen.clone(),
        })
    );
    assert!(saved(&harness.intent(Intent::ClearShortcut(MIC))));
    assert_eq!(row(&harness, MIC).shortcut, "Aucune");
    assert_eq!(watched(&harness).and_then(|list| list.mic), None);
    assert!(saved(&harness.intent(Intent::ClearShortcut(DEAFEN))));
    assert_eq!(watched(&harness), None, "nothing left to follow");

    // Push-to-talk cleared: no key followed any more, even in push-to-talk.
    harness.model.prefs.audio.activation = Activation::PushToTalk;
    harness.model.prefs.push_to_talk = Some(key("f13"));
    assert!(watched(&harness).is_some());
    assert!(saved(
        &harness.intent(Intent::ClearShortcut(ShortcutLine::PushToTalk))
    ));
    assert_eq!(watched(&harness), None);
}

/// F145: the button's action, toggle sound included (F137). Deliberate choice: unlike the button, the
/// shortcut also acts under a modal window (it is used from a game);
/// it does nothing during an input.
#[test]
fn a_shortcut_does_what_the_button_does_even_under_a_modal() {
    let mut harness = Harness::new();
    let (mic, deafen) = (ShortcutAction::ToggleMic, ShortcutAction::ToggleDeafen);
    let commands = harness.model.shortcut_pressed(mic, &harness.states);
    assert!(matches!(
        commands.as_slice(),
        [
            Command::SaveAudio(_),
            Command::Cue(crate::audio::CueKind::MicMuted)
        ]
    ));
    assert_eq!(harness.model.prefs.audio.mute, MuteState::MicMuted);
    harness.model.shortcut_pressed(deafen, &harness.states);
    assert_eq!(harness.model.prefs.audio.mute, MuteState::Deafened);
    harness.model.shortcut_pressed(deafen, &harness.states);
    assert_eq!(
        harness.model.prefs.audio.mute,
        MuteState::MicMuted,
        "like the button: the previous microphone state comes back"
    );
    // Under the add-a-server window, where the button would be refused:
    // the shortcut acts all the same.
    harness.intent(Intent::OpenAddServer);
    harness.model.shortcut_pressed(mic, &harness.states);
    assert_eq!(harness.model.prefs.audio.mute, MuteState::Open);
    harness.intent(Intent::Cancel);

    open_shortcuts(&mut harness);
    harness.intent(Intent::EditShortcut(MIC));
    assert!(
        harness
            .model
            .shortcut_pressed(mic, &harness.states)
            .is_empty()
    );
    assert_eq!(harness.model.prefs.audio.mute, MuteState::Open);
}

/// F145: microphone cut by an admin, the microphone shortcut does nothing; the
/// headset stays usable, like its button.
#[test]
fn the_mic_shortcut_does_nothing_while_muted_by_an_admin() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.intent(Intent::JoinVoice(channel(SALON)));
    harness.message(
        ServerId(1),
        ServerMessage::VoiceJoined {
            user_id: user(ME),
            channel_id: channel(SALON),
            server_mute: ServerMute::Muted,
            self_voice: disvoice_protocol::SelfVoice::Open,
            speech: disvoice_protocol::SpeechRight::Allowed,
            reason: disvoice_protocol::VoiceJoinReason::Joined,
        },
    );
    assert_eq!(harness.view().controls.mic_lock, Some(MicLock::Admin));
    let mic = harness
        .model
        .shortcut_pressed(ShortcutAction::ToggleMic, &harness.states);
    assert!(mic.is_empty());
    assert_eq!(harness.model.prefs.audio.mute, MuteState::Open);
    harness
        .model
        .shortcut_pressed(ShortcutAction::ToggleDeafen, &harness.states);
    assert_eq!(harness.model.prefs.audio.mute, MuteState::Deafened);
}

/// F103 and F145: a refusal to listen to the shortcuts is kept for
/// the tab, without a banner (no text is stopped); the push-to-talk
/// refusal is explained as before, and also in the tab (F142);
/// a successful listening clears everything.
#[test]
fn a_refused_shortcut_watch_is_kept_apart_from_the_push_to_talk() {
    let mut harness = Harness::new();
    harness.model.prefs.audio.activation = Activation::PushToTalk;
    harness.model.prefs.push_to_talk = Some(InputBinding::Mouse(MouseButton::Back));
    let list = harness.model.watch_request().expect("to follow").list;
    harness.model.inputs_watched(
        &list,
        &vec![
            (MIC, InputError::PermissionDenied),
            (DEAFEN, InputError::PermissionDenied),
        ],
    );
    assert_eq!(harness.view().notice, None);
    assert_eq!(harness.model.input_error, None);
    open_shortcuts(&mut harness);
    assert_eq!(
        shortcuts(&harness).unavailable,
        Some(InputError::PermissionDenied)
    );

    harness.model.inputs_watched(
        &list,
        &vec![(ShortcutLine::PushToTalk, InputError::Unavailable)],
    );
    assert!(
        harness
            .view()
            .said()
            .is_some_and(|notice| notice.contains("Push-to-talk"))
    );
    assert_eq!(
        shortcuts(&harness).unavailable,
        Some(InputError::Unavailable)
    );
    harness.model.inputs_watched(&list, &Vec::new());
    assert_eq!(harness.model.input_error, None);

    // Shortcuts refused, then both cleared: no more refusal displayed.
    harness
        .model
        .inputs_watched(&list, &vec![(MIC, InputError::PermissionDenied)]);
    assert!(shortcuts(&harness).unavailable.is_some());
    harness.intent(Intent::ClearShortcut(MIC));
    assert!(
        shortcuts(&harness).unavailable.is_some(),
        "the headset stays"
    );
    harness.intent(Intent::ClearShortcut(DEAFEN));
    assert_eq!(shortcuts(&harness).unavailable, None);
}

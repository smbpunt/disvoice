//! Raccourcis du micro et du casque (F143 à F145) et touche de
//! push-to-talk (F100) : valeurs par défaut, saisie avec modificateurs,
//! « Effacer », refus d'un raccourci déjà pris, ce que l'écoute suit, et
//! l'appui sur un raccourci, qui fait ce que fait le bouton.

use disvoice_protocol::{Role, ServerMessage, ServerMute};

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
            other => panic!("onglet raccourcis attendu, reçu {other:?}"),
        },
        other => panic!("réglages attendus, reçu {other:?}"),
    }
}

/// Page de réglages ouverte sur l'onglet « Raccourcis » (F142).
fn open_shortcuts(harness: &mut Harness) {
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Shortcuts));
}

fn row(harness: &Harness, line: ShortcutLine) -> ShortcutRowView {
    shortcuts(harness)
        .rows
        .into_iter()
        .find(|row| row.line == line)
        .expect("ligne affichée")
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

/// F142 et F144 : trois lignes dans l'ordre ; micro et casque ont les
/// valeurs du système, le push-to-talk n'a pas de touche.
#[test]
fn the_three_lines_start_with_the_system_defaults() {
    let mut harness = Harness::new();
    open_shortcuts(&mut harness);
    let view = shortcuts(&harness);
    let lines: Vec<_> = view.rows.iter().map(|row| row.line).collect();
    assert_eq!(lines, ShortcutLine::ALL);
    let defaults = Shortcuts::default();
    // Valeurs du style de clavier du système (`KeyboardStyle::current`,
    // vérifié à part) : le test vaut sur Mac comme sur PC.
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

/// F143 : « Modifier » attend une touche avec ses modificateurs, ou un
/// bouton de souris avec les modificateurs tenus ; le choix est
/// enregistré.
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

    // Bouton de souris : les modificateurs tenus lors du clic, même
    // appuyés avant « Modifier » (aucun `ModifiersChanged` reçu).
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

    // Échap annule la saisie sans rien changer.
    harness.intent(Intent::EditShortcut(MIC));
    assert!(harness.intent(press("escape", &[])).is_empty());
    assert!(!harness.view().captures_input());
    assert_eq!(row(&harness, MIC).shortcut, label(&chosen));
}

/// F143 : un modificateur seul n'est pas un raccourci (la saisie
/// continue), ni quatre modificateurs ; le clic gauche n'arrive jamais
/// (`MouseButton` ne l'a pas, voir `input::shortcut`).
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

/// F145 : un raccourci déjà pris par une autre ligne est refusé avec le
/// texte de la spec, dans les deux sens, y compris avec la touche de
/// push-to-talk ; la saisie continue.
#[test]
fn a_shortcut_taken_by_another_line_is_refused_both_ways() {
    let mut harness = Harness::new();
    harness.model.prefs.shortcuts = Shortcuts::defaults(KeyboardStyle::Pc);
    open_shortcuts(&mut harness);

    // Casque sur le raccourci du micro.
    harness.intent(Intent::EditShortcut(DEAFEN));
    assert!(harness.intent(press("m", &[Control, Shift])).is_empty());
    let refused = row(&harness, DEAFEN);
    assert!(refused.capturing);
    assert_eq!(
        refused.error.as_deref(),
        Some("Déjà utilisé par « Couper ou rétablir le micro »")
    );
    // Micro sur le raccourci du casque.
    harness.intent(Intent::EditShortcut(MIC));
    assert!(harness.intent(press("d", &[Control, Shift])).is_empty());
    assert_eq!(
        row(&harness, MIC).error.as_deref(),
        Some("Déjà utilisé par « Couper ou rétablir le son »")
    );
    harness.intent(Intent::Cancel);

    // Push-to-talk sur F13, puis micro sur F13, seul ou avec Ctrl : refusé
    // (l'écoute ouvre le push-to-talk quels que soient les modificateurs).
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

    // Push-to-talk sur M, pris par Ctrl+Maj+M du micro (même touche,
    // autres modificateurs) : refusé.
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

    // Casque sur F14 seul, puis push-to-talk sur F14 : refusé, la touche
    // reste F13.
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

/// F142 : « Effacer » retire le raccourci, qui n'est plus suivi ; il le
/// reste après un redémarrage (voir `audio_prefs`).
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
            mic: defaults.mic.clone(),
            deafen: defaults.deafen.clone(),
        })
    );
    assert!(saved(&harness.intent(Intent::ClearShortcut(MIC))));
    assert_eq!(row(&harness, MIC).shortcut, "Aucune");
    assert_eq!(watched(&harness).and_then(|list| list.mic), None);
    assert!(saved(&harness.intent(Intent::ClearShortcut(DEAFEN))));
    assert_eq!(watched(&harness), None, "plus rien à suivre");

    // Push-to-talk effacé : plus de touche suivie, même en push-to-talk.
    harness.model.prefs.audio.activation = Activation::PushToTalk;
    harness.model.prefs.push_to_talk = Some(key("f13"));
    assert!(watched(&harness).is_some());
    assert!(saved(
        &harness.intent(Intent::ClearShortcut(ShortcutLine::PushToTalk))
    ));
    assert_eq!(watched(&harness), None);
}

/// F145 : l'action du bouton, son de la bascule compris (F137). Choix assumé : contrairement au bouton, le
/// raccourci agit aussi sous une fenêtre modale (il sert depuis un jeu) ;
/// il ne fait rien pendant une saisie.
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
        "comme le bouton : le micro d'avant revient"
    );
    // Sous la fenêtre d'ajout d'un serveur, où le bouton serait refusé :
    // le raccourci agit quand même.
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

/// F145 : micro coupé par un admin, le raccourci micro ne fait rien ; le
/// casque reste utilisable, comme son bouton.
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
            reason: disvoice_protocol::VoiceJoinReason::Joined,
        },
    );
    assert!(harness.view().controls.server_muted);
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

/// F103 et F145 : un refus de l'écoute des raccourcis est gardé pour
/// l'onglet, sans bandeau (aucun texte n'est arrêté) ; le refus du
/// push-to-talk s'explique comme avant, et aussi dans l'onglet (F142) ;
/// une écoute réussie efface tout.
#[test]
fn a_refused_shortcut_watch_is_kept_apart_from_the_push_to_talk() {
    let mut harness = Harness::new();
    harness.model.prefs.audio.activation = Activation::PushToTalk;
    harness.model.prefs.push_to_talk = Some(InputBinding::Mouse(MouseButton::Back));
    let list = harness.model.watch_request().expect("à suivre").list;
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
            .notice
            .is_some_and(|notice| notice.contains("Push-to-talk"))
    );
    assert_eq!(
        shortcuts(&harness).unavailable,
        Some(InputError::Unavailable)
    );
    harness.model.inputs_watched(&list, &Vec::new());
    assert_eq!(harness.model.input_error, None);

    // Raccourcis refusés, puis tous deux effacés : plus de refus affiché.
    harness
        .model
        .inputs_watched(&list, &vec![(MIC, InputError::PermissionDenied)]);
    assert!(shortcuts(&harness).unavailable.is_some());
    harness.intent(Intent::ClearShortcut(MIC));
    assert!(shortcuts(&harness).unavailable.is_some(), "le casque reste");
    harness.intent(Intent::ClearShortcut(DEAFEN));
    assert_eq!(shortcuts(&harness).unavailable, None);
}

use super::*;
use crate::input::MouseButton;

fn key(name: &str) -> InputBinding {
    InputBinding::Key(KeyName::new(name).unwrap())
}

fn shortcut(name: &str, modifiers: &[ModifierKey]) -> Shortcut {
    Shortcut::new(key(name), Modifiers::from_keys(modifiers.iter().copied())).unwrap()
}

use ModifierKey::{Alt, Command, Control, Shift};

/// F143 : une touche ou un bouton de souris avec 0 à 3 modificateurs ; un
/// modificateur seul n'est pas un raccourci.
#[test]
fn a_shortcut_is_a_key_or_button_with_up_to_three_modifiers() {
    assert!(Shortcut::new(key("f13"), Modifiers::NONE).is_ok());
    assert!(Shortcut::new(key("m"), Modifiers::from_keys([Control, Alt, Shift])).is_ok());
    assert!(
        Shortcut::new(
            InputBinding::Mouse(MouseButton::Middle),
            Modifiers::from_keys([Command])
        )
        .is_ok()
    );
    assert_eq!(
        Shortcut::new(key("m"), Modifiers::from_keys(ModifierKey::ALL)),
        Err(ShortcutError::TooManyModifiers)
    );
    for modifier in ["ctrl", "alt", "shift", "cmd"] {
        assert_eq!(
            Shortcut::new(key(modifier), Modifiers::NONE),
            Err(ShortcutError::ModifierAlone),
            "{modifier}"
        );
        assert_eq!(
            Shortcut::new(key(modifier), Modifiers::from_keys([Shift])),
            Err(ShortcutError::ModifierAlone),
            "{modifier} avec Maj"
        );
    }
}

/// F143 : le clic gauche n'est pas un raccourci, même relu d'un fichier ;
/// un fichier ne peut pas non plus faire passer un modificateur seul.
#[test]
fn the_left_click_and_a_lone_modifier_are_refused_when_reloaded() {
    for refused in [
        r#"{"key":{"type":"mouse","name":"left"},"modifiers":[]}"#,
        r#"{"key":{"type":"key","name":"shift"},"modifiers":["control"]}"#,
        r#"{"key":{"type":"key","name":"m"},"modifiers":["control","alt","shift","command"]}"#,
    ] {
        assert!(
            serde_json::from_str::<Shortcut>(refused).is_err(),
            "{refused}"
        );
    }
    let kept = shortcut("m", &[Command, Shift]);
    let text = serde_json::to_string(&kept).unwrap();
    assert_eq!(serde_json::from_str::<Shortcut>(&text).unwrap(), kept);
}

/// F144 : valeurs par défaut de chaque système, avec leur libellé.
#[test]
fn defaults_follow_the_system() {
    let mac = Shortcuts::defaults(KeyboardStyle::Mac);
    let pc = Shortcuts::defaults(KeyboardStyle::Pc);
    let label = |shortcut: Option<&Shortcut>, style| shortcut.map(|s| s.label(style));
    assert_eq!(
        label(mac.mic.as_ref(), KeyboardStyle::Mac).as_deref(),
        Some("⌘⇧M")
    );
    assert_eq!(
        label(mac.deafen.as_ref(), KeyboardStyle::Mac).as_deref(),
        Some("⌘⇧D")
    );
    assert_eq!(
        label(pc.mic.as_ref(), KeyboardStyle::Pc).as_deref(),
        Some("Ctrl+Maj+M")
    );
    assert_eq!(
        label(pc.deafen.as_ref(), KeyboardStyle::Pc).as_deref(),
        Some("Ctrl+Maj+D")
    );
    assert_eq!(mac.mic, Some(shortcut("m", &[Command, Shift])));
    assert_eq!(pc.deafen, Some(shortcut("d", &[Control, Shift])));
    let expected = if cfg!(target_os = "macos") { mac } else { pc };
    assert_eq!(Shortcuts::default(), expected);
}

#[test]
fn labels_list_every_modifier() {
    let all = shortcut("f5", &[Control, Alt, Command]);
    assert_eq!(all.label(KeyboardStyle::Pc), "Ctrl+Alt+Win+F5");
    assert_eq!(all.label(KeyboardStyle::Mac), "⌃⌥⌘F5");
    let mouse = Shortcut::new(
        InputBinding::Mouse(MouseButton::Back),
        Modifiers::from_keys([Shift]),
    )
    .unwrap();
    assert_eq!(mouse.label(KeyboardStyle::Pc), "Maj+Souris : précédent");
    assert_eq!(shortcut("space", &[]).label(KeyboardStyle::Mac), "Espace");
}

/// F145 : un raccourci déjà pris par une autre ligne est refusé, dans les
/// deux sens, push-to-talk compris ; sa propre ligne ne le bloque pas.
#[test]
fn a_shortcut_taken_by_another_line_is_refused() {
    let mic = ShortcutLine::Toggle(ShortcutAction::ToggleMic);
    let deafen = ShortcutLine::Toggle(ShortcutAction::ToggleDeafen);
    let shortcuts = Shortcuts::defaults(KeyboardStyle::Pc);
    let ctrl_shift = Modifiers::from_keys([Control, Shift]);
    let push_to_talk = key("f13");
    let taken = |line, binding: &InputBinding, modifiers| {
        taken_by(line, binding, modifiers, Some(&push_to_talk), &shortcuts)
    };
    assert_eq!(taken(deafen, &key("m"), ctrl_shift), Some(mic));
    assert_eq!(taken(mic, &key("d"), ctrl_shift), Some(deafen));
    assert_eq!(taken(mic, &key("m"), ctrl_shift), None, "sa propre ligne");
    assert_eq!(taken(mic, &key("m"), Modifiers::from_keys([Control])), None);
    // Push-to-talk → raccourci : F13 est pris, avec ou sans
    // modificateurs (l'écoute ouvre le push-to-talk quels qu'ils soient).
    assert_eq!(
        taken(mic, &push_to_talk, Modifiers::NONE),
        Some(ShortcutLine::PushToTalk)
    );
    assert_eq!(
        taken(mic, &push_to_talk, Modifiers::from_keys([Control])),
        Some(ShortcutLine::PushToTalk)
    );
    // Raccourci → push-to-talk : la touche d'un raccourci est prise, quels
    // que soient ses modificateurs.
    let mut plain = shortcuts.clone();
    plain.set(ShortcutAction::ToggleDeafen, Some(shortcut("f14", &[])));
    let taken_by_ptt = |binding: &InputBinding| {
        taken_by(
            ShortcutLine::PushToTalk,
            binding,
            Modifiers::NONE,
            None,
            &plain,
        )
    };
    assert_eq!(taken_by_ptt(&key("f14")), Some(deafen));
    assert_eq!(taken_by_ptt(&key("m")), Some(mic), "Ctrl+Maj+M");
    assert_eq!(taken_by_ptt(&key("k")), None);
    // Push-to-talk sur Maj : pris par tout raccourci qui exige Maj, dans
    // les deux sens.
    assert_eq!(taken_by_ptt(&key("shift")), Some(mic));
    assert_eq!(taken_by_ptt(&key("alt")), None);
    let shift = key("shift");
    assert_eq!(
        taken_by(mic, &key("k"), ctrl_shift, Some(&shift), &shortcuts),
        Some(ShortcutLine::PushToTalk)
    );
    assert_eq!(
        taken_by(
            mic,
            &key("k"),
            Modifiers::from_keys([Control]),
            Some(&shift),
            &shortcuts
        ),
        None
    );
    assert_eq!(
        taken_message(mic),
        "Déjà utilisé par « Couper ou rétablir le micro »"
    );
    assert_eq!(
        taken_message(ShortcutLine::PushToTalk),
        "Déjà utilisé par « Push-to-talk »"
    );
}

/// F144 : un fichier sans raccourci prend les valeurs par défaut ; un
/// raccourci effacé reste effacé.
#[test]
fn missing_shortcuts_take_the_defaults_and_cleared_ones_stay_cleared() {
    let reloaded: Shortcuts = serde_json::from_str("{}").unwrap();
    assert_eq!(reloaded, Shortcuts::default());
    let reloaded: Shortcuts = serde_json::from_str(r#"{"mic":null}"#).unwrap();
    assert_eq!(reloaded.mic, None);
    assert_eq!(reloaded.deafen, Shortcuts::default().deafen);
}

#[test]
fn the_lines_are_named_as_in_the_tab() {
    let labels: Vec<_> = ShortcutLine::ALL.iter().map(|line| line.label()).collect();
    assert_eq!(
        labels,
        [
            "Push-to-talk",
            "Couper ou rétablir le micro",
            "Couper ou rétablir le son"
        ]
    );
}

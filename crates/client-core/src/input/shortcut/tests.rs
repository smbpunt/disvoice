use super::*;
use crate::input::MouseButton;

fn key(name: &str) -> InputBinding {
    InputBinding::Key(KeyName::new(name).unwrap())
}

fn shortcut(name: &str, modifiers: &[ModifierKey]) -> Shortcut {
    Shortcut::new(key(name), Modifiers::from_keys(modifiers.iter().copied())).unwrap()
}

use ModifierKey::{Alt, Command, Control, Shift};

/// F143: a key or a mouse button with 0 to 3 modifiers; a
/// lone modifier is not a shortcut.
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
            "{modifier} with Shift"
        );
    }
}

/// F143: the left click is not a shortcut, even read from a file;
/// a file cannot pass off a lone modifier as one either.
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

/// F144: default values for each system, with their label.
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
    let expected = match KeyboardStyle::current() {
        KeyboardStyle::Mac => mac,
        KeyboardStyle::Pc => pc,
    };
    assert_eq!(Shortcuts::default(), expected);
}

/// Style de clavier : Mac sous macOS, PC ailleurs.
#[test]
fn the_keyboard_style_follows_the_system() {
    let expected = if cfg!(target_os = "macos") {
        KeyboardStyle::Mac
    } else {
        KeyboardStyle::Pc
    };
    assert_eq!(KeyboardStyle::current(), expected);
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

/// F144: a file without shortcuts takes the default values; a
/// cleared shortcut stays cleared.
#[test]
fn missing_shortcuts_take_the_defaults_and_cleared_ones_stay_cleared() {
    let reloaded: Shortcuts = serde_json::from_str("{}").unwrap();
    assert_eq!(reloaded, Shortcuts::default());
    let reloaded: Shortcuts = serde_json::from_str(r#"{"mic":null}"#).unwrap();
    assert_eq!(reloaded.mic, None);
    assert_eq!(reloaded.deafen, Shortcuts::default().deafen);
}

use super::*;
use crate::input::{KeyName, KeyboardStyle, ModifierKey, Shortcut};

use ModifierKey::{Control, Shift};

fn key(name: &str) -> InputBinding {
    InputBinding::Key(KeyName::new(name).unwrap())
}

fn shortcut(name: &str, modifiers: &[ModifierKey]) -> Shortcut {
    Shortcut::new(key(name), Modifiers::from_keys(modifiers.iter().copied())).unwrap()
}

/// Without a priority speaker key.
fn chosen<'a>(push_to_talk: Option<&'a InputBinding>, shortcuts: &'a Shortcuts) -> ChosenKeys<'a> {
    ChosenKeys {
        push_to_talk,
        priority_speaker: None,
        shortcuts,
    }
}

/// F145: a shortcut already taken by another line is refused, in both
/// directions, push-to-talk included; its own line does not block it.
#[test]
fn a_shortcut_taken_by_another_line_is_refused() {
    let mic = ShortcutLine::Toggle(ShortcutAction::ToggleMic);
    let deafen = ShortcutLine::Toggle(ShortcutAction::ToggleDeafen);
    let shortcuts = Shortcuts::defaults(KeyboardStyle::Pc);
    let ctrl_shift = Modifiers::from_keys([Control, Shift]);
    let push_to_talk = key("f13");
    let taken = |line, binding: &InputBinding, modifiers| {
        taken_by(
            line,
            binding,
            modifiers,
            chosen(Some(&push_to_talk), &shortcuts),
        )
    };
    assert_eq!(taken(deafen, &key("m"), ctrl_shift), Some(mic));
    assert_eq!(taken(mic, &key("d"), ctrl_shift), Some(deafen));
    assert_eq!(taken(mic, &key("m"), ctrl_shift), None, "sa propre ligne");
    assert_eq!(taken(mic, &key("m"), Modifiers::from_keys([Control])), None);
    // Push-to-talk → shortcut: F13 is taken, with or without
    // modifiers (the listener opens push-to-talk whatever they are).
    assert_eq!(
        taken(mic, &push_to_talk, Modifiers::NONE),
        Some(ShortcutLine::PushToTalk)
    );
    assert_eq!(
        taken(mic, &push_to_talk, Modifiers::from_keys([Control])),
        Some(ShortcutLine::PushToTalk)
    );
    // Shortcut → push-to-talk: the key of a shortcut is taken, whatever
    // its modifiers.
    let mut plain = shortcuts.clone();
    plain.set(ShortcutAction::ToggleDeafen, Some(shortcut("f14", &[])));
    let taken_by_ptt = |binding: &InputBinding| {
        taken_by(
            ShortcutLine::PushToTalk,
            binding,
            Modifiers::NONE,
            chosen(None, &plain),
        )
    };
    assert_eq!(taken_by_ptt(&key("f14")), Some(deafen));
    assert_eq!(taken_by_ptt(&key("m")), Some(mic), "Ctrl+Maj+M");
    assert_eq!(taken_by_ptt(&key("k")), None);
    // Push-to-talk on a modifier: never in conflict with a shortcut
    // that requires it, in both directions, on both sets of
    // defaults.
    for style in [KeyboardStyle::Mac, KeyboardStyle::Pc] {
        let defaults = Shortcuts::defaults(style);
        for modifier in ["ctrl", "shift", "cmd"] {
            let ptt = key(modifier);
            assert_eq!(
                taken_by(
                    ShortcutLine::PushToTalk,
                    &ptt,
                    Modifiers::NONE,
                    chosen(None, &defaults)
                ),
                None,
                "{modifier}"
            );
            assert_eq!(
                taken_by(mic, &key("k"), ctrl_shift, chosen(Some(&ptt), &defaults)),
                None,
                "{modifier}"
            );
        }
    }
    assert_eq!(
        taken_text(mic, Lang::Fr),
        "Déjà utilisé par « Couper ou rétablir le micro »"
    );
    assert_eq!(
        taken_text(ShortcutLine::PushToTalk, Lang::Fr),
        "Déjà utilisé par « Push-to-talk »"
    );
}

/// F432: the priority speaker key is refused where another row has it, and
/// takes it from every other row, push-to-talk included.
#[test]
fn the_priority_speaker_key_is_taken_both_ways() {
    let (push_to_talk, priority) = (key("f13"), key("f15"));
    let shortcuts = Shortcuts::defaults(KeyboardStyle::Pc);
    let chosen = ChosenKeys {
        push_to_talk: Some(&push_to_talk),
        priority_speaker: Some(&priority),
        shortcuts: &shortcuts,
    };
    let mic = ShortcutLine::Toggle(ShortcutAction::ToggleMic);
    let taken = |line, binding: &InputBinding| taken_by(line, binding, Modifiers::NONE, chosen);
    let line = ShortcutLine::PrioritySpeaker;
    assert_eq!(taken(line, &push_to_talk), Some(ShortcutLine::PushToTalk));
    assert_eq!(taken(line, &key("m")), Some(mic));
    assert_eq!(taken(line, &priority), None, "its own row");
    assert_eq!(taken(ShortcutLine::PushToTalk, &priority), Some(line));
    assert_eq!(taken(mic, &priority), Some(line));
    let with_ctrl = Modifiers::from_keys([Control]);
    assert_eq!(taken_by(mic, &priority, with_ctrl, chosen), Some(line));
    assert_eq!(
        taken_text(line, Lang::Fr),
        "Déjà utilisé par « Parole prioritaire »"
    );
    assert_eq!(
        taken_text(line, Lang::En),
        "Already used by “Priority speaker”"
    );
}

#[test]
fn the_lines_are_named_as_in_the_tab() {
    let labels: Vec<_> = ShortcutLine::ALL
        .iter()
        .map(|line| line.text(Lang::Fr))
        .collect();
    assert_eq!(
        labels,
        [
            "Push-to-talk",
            "Parole prioritaire",
            "Couper ou rétablir le micro",
            "Couper ou rétablir le son"
        ]
    );
}

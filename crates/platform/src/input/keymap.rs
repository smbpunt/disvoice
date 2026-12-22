//! Translation of the chosen key (GPUI names, F100) into each
//! system's codes, and what each followed line requires of modifiers (F143).
//! Pure data, tested on all systems.
//!
//! Named keys (F1 to F24, arrows, Space…) sit in the same place on
//! all keyboard layouts: their code is fixed. A character key
//! ("a", "é", "&"…) depends on the layout: each system translates it
//! into codes on each listen, from the active layout (see `layer`).

use disvoice_client_core::{
    InputBinding, InputEvent, Modifiers, MouseButton, ShortcutLine, WatchList,
};

/// Lines to follow: the push-to-talk and priority speaker keys, modifiers
/// ignored (`None`, F100, F432), then each shortcut with exactly its
/// modifiers (F143).
pub(crate) fn entries(
    list: &WatchList,
) -> impl Iterator<Item = (ShortcutLine, &InputBinding, Option<Modifiers>)> {
    let held = [
        (ShortcutLine::PushToTalk, &list.push_to_talk),
        (ShortcutLine::PrioritySpeaker, &list.priority_speaker),
    ];
    let held = held
        .into_iter()
        .filter_map(|(line, binding)| Some((line, binding.as_ref()?, None)));
    let shortcuts = list.shortcuts().map(|(action, shortcut)| {
        (
            ShortcutLine::Toggle(action),
            shortcut.key(),
            Some(shortcut.modifiers()),
        )
    });
    held.chain(shortcuts)
}

/// Effect of a line's key movement, given the held modifiers:
/// a shortcut is "pressed" only with exactly its
/// modifiers; a release always counts.
pub(crate) fn gate(
    event: InputEvent,
    required: Option<Modifiers>,
    held: Modifiers,
) -> Option<InputEvent> {
    match (event, required) {
        (InputEvent::Released, _) | (InputEvent::Pressed, None) => Some(event),
        (InputEvent::Pressed, Some(required)) => (required == held).then_some(event),
    }
}

/// Chosen key, classified: named, character, lone modifier, or
/// mouse button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// Key with a fixed place.
    Named(NamedKey),
    /// Key that produces this character (lowercase) on the active
    /// layout.
    Char(char),
    /// Lone modifier, left or right.
    Modifier(Modifier),
    /// Mouse button.
    Mouse(MouseButton),
}

/// Modifier usable alone (F100).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Modifier {
    Control,
    Alt,
    Shift,
    /// Cmd on macOS, Windows key on Windows.
    Command,
}

/// Key with a fixed place, named as in GPUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NamedKey {
    Space,
    Enter,
    Tab,
    Backspace,
    Escape,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    Insert,
    Delete,
    /// "Menu" key (Windows).
    Menu,
    /// Browser "back" and "forward" keys (Windows).
    BrowserBack,
    BrowserForward,
    /// F1 to F24.
    Function(u8),
}

/// Classifies the chosen key; `None` if no system knows how to follow it.
pub(crate) fn target(binding: &InputBinding) -> Option<Target> {
    let name = match binding {
        InputBinding::Mouse(button) => return Some(Target::Mouse(*button)),
        InputBinding::Key(name) => name.as_str(),
    };
    if let Some(modifier) = modifier(name) {
        return Some(Target::Modifier(modifier));
    }
    if let Some(key) = named(name) {
        return Some(Target::Named(key));
    }
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        (Some(single), None) => Some(Target::Char(single)),
        _ => None,
    }
}

fn modifier(name: &str) -> Option<Modifier> {
    Some(match name {
        "ctrl" => Modifier::Control,
        "alt" => Modifier::Alt,
        "shift" => Modifier::Shift,
        "cmd" => Modifier::Command,
        _ => return None,
    })
}

fn named(name: &str) -> Option<NamedKey> {
    Some(match name {
        "space" => NamedKey::Space,
        "enter" => NamedKey::Enter,
        "tab" => NamedKey::Tab,
        "backspace" => NamedKey::Backspace,
        "escape" => NamedKey::Escape,
        "up" => NamedKey::Up,
        "down" => NamedKey::Down,
        "left" => NamedKey::Left,
        "right" => NamedKey::Right,
        "pageup" => NamedKey::PageUp,
        "pagedown" => NamedKey::PageDown,
        "home" => NamedKey::Home,
        "end" => NamedKey::End,
        "insert" => NamedKey::Insert,
        "delete" => NamedKey::Delete,
        "menu" => NamedKey::Menu,
        "back" => NamedKey::BrowserBack,
        "forward" => NamedKey::BrowserForward,
        _ => {
            let number: u8 = name.strip_prefix('f')?.parse().ok()?;
            if !(1..=24).contains(&number) {
                return None;
            }
            NamedKey::Function(number)
        }
    })
}

impl NamedKey {
    /// macOS virtual key codes (`kVK_…`); empty if a Mac keyboard
    /// does not have this key.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn mac_codes(self) -> &'static [u16] {
        match self {
            Self::Space => &[49],
            // Enter and numeric keypad Enter: GPUI names them the same.
            Self::Enter => &[36, 76],
            Self::Tab => &[48],
            Self::Backspace => &[51],
            Self::Escape => &[53],
            Self::Up => &[126],
            Self::Down => &[125],
            Self::Left => &[123],
            Self::Right => &[124],
            Self::PageUp => &[116],
            Self::PageDown => &[121],
            Self::Home => &[115],
            Self::End => &[119],
            // GPUI names the Apple keyboards' Help key "insert".
            Self::Insert => &[114],
            Self::Delete => &[117],
            Self::Menu | Self::BrowserBack | Self::BrowserForward => &[],
            Self::Function(number) => match number {
                1 => &[122],
                2 => &[120],
                3 => &[99],
                4 => &[118],
                5 => &[96],
                6 => &[97],
                7 => &[98],
                8 => &[100],
                9 => &[101],
                10 => &[109],
                11 => &[103],
                12 => &[111],
                13 => &[105],
                14 => &[107],
                15 => &[113],
                16 => &[106],
                17 => &[64],
                18 => &[79],
                19 => &[80],
                20 => &[90],
                _ => &[],
            },
        }
    }

    /// Windows virtual key code (`VK_…`).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn windows_vk(self) -> u16 {
        match self {
            Self::Space => 0x20,
            Self::Enter => 0x0D,
            Self::Tab => 0x09,
            Self::Backspace => 0x08,
            Self::Escape => 0x1B,
            Self::Up => 0x26,
            Self::Down => 0x28,
            Self::Left => 0x25,
            Self::Right => 0x27,
            Self::PageUp => 0x21,
            Self::PageDown => 0x22,
            Self::Home => 0x24,
            Self::End => 0x23,
            Self::Insert => 0x2D,
            Self::Delete => 0x2E,
            Self::Menu => 0x5D,
            Self::BrowserBack => 0xA6,
            Self::BrowserForward => 0xA7,
            // VK_F1 = 0x70 … VK_F24 = 0x87.
            Self::Function(number) => 0x70 + u16::from(number) - 1,
        }
    }
}

impl Modifier {
    /// Windows virtual codes of the modifier, one per side (`VK_LSHIFT`
    /// and `VK_RSHIFT`…): releasing one side does not release the other.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn windows_vks(self) -> &'static [u16] {
        match self {
            Self::Shift => &[0xA0, 0xA1],
            Self::Control => &[0xA2, 0xA3],
            Self::Alt => &[0xA4, 0xA5],
            Self::Command => &[0x5B, 0x5C],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_client_core::{KeyName, ModifierKey, Shortcut, ShortcutAction};

    /// F100 and F143: push-to-talk ignores modifiers, a
    /// shortcut requires exactly its own.
    #[test]
    fn a_shortcut_needs_exactly_its_modifiers() {
        let ctrl_shift = Modifiers::from_keys([ModifierKey::Control, ModifierKey::Shift]);
        let ctrl = Modifiers::from_keys([ModifierKey::Control]);
        let pressed = InputEvent::Pressed;
        assert_eq!(gate(pressed, None, ctrl), Some(pressed));
        assert_eq!(gate(pressed, Some(ctrl_shift), ctrl_shift), Some(pressed));
        assert_eq!(gate(pressed, Some(ctrl_shift), ctrl), None);
        assert_eq!(
            gate(pressed, Some(ctrl), ctrl_shift),
            None,
            "one modifier too many"
        );
        assert_eq!(gate(pressed, Some(Modifiers::NONE), ctrl), None);
        assert_eq!(
            gate(InputEvent::Released, Some(ctrl_shift), Modifiers::NONE),
            Some(InputEvent::Released)
        );
    }

    #[test]
    fn every_watched_line_is_listed() {
        let m = InputBinding::Key(KeyName::new("m").unwrap());
        let shortcut = Shortcut::new(m.clone(), Modifiers::NONE).unwrap();
        let list = WatchList {
            push_to_talk: Some(InputBinding::Mouse(MouseButton::Back)),
            priority_speaker: Some(InputBinding::Mouse(MouseButton::Forward)),
            mic: None,
            deafen: Some(shortcut),
        };
        let lines: Vec<_> = entries(&list).collect();
        assert_eq!(
            lines,
            [
                (
                    ShortcutLine::PushToTalk,
                    &InputBinding::Mouse(MouseButton::Back),
                    None
                ),
                (
                    ShortcutLine::PrioritySpeaker,
                    &InputBinding::Mouse(MouseButton::Forward),
                    None
                ),
                (
                    ShortcutLine::Toggle(ShortcutAction::ToggleDeafen),
                    &m,
                    Some(Modifiers::NONE)
                ),
            ]
        );
    }

    fn key(name: &str) -> Option<Target> {
        target(&InputBinding::Key(KeyName::new(name).unwrap()))
    }

    #[test]
    fn names_are_classified() {
        assert_eq!(key("f13"), Some(Target::Named(NamedKey::Function(13))));
        assert_eq!(key("space"), Some(Target::Named(NamedKey::Space)));
        assert_eq!(key("a"), Some(Target::Char('a')));
        assert_eq!(key("é"), Some(Target::Char('é')));
        assert_eq!(key("+"), Some(Target::Char('+')));
        assert_eq!(key("shift"), Some(Target::Modifier(Modifier::Shift)));
        assert_eq!(key("cmd"), Some(Target::Modifier(Modifier::Command)));
        assert_eq!(
            target(&InputBinding::Mouse(MouseButton::Back)),
            Some(Target::Mouse(MouseButton::Back))
        );
        for unknown in ["f0", "f25", "capslock", "ab"] {
            assert_eq!(key(unknown), None, "{unknown}");
        }
    }

    #[test]
    fn named_keys_have_system_codes() {
        assert_eq!(NamedKey::Function(1).windows_vk(), 0x70);
        assert_eq!(NamedKey::Function(24).windows_vk(), 0x87);
        assert_eq!(NamedKey::Function(13).mac_codes(), [105]);
        assert_eq!(NamedKey::Enter.mac_codes(), [36, 76]);
        // No F21 or menu key on an Apple keyboard.
        assert!(NamedKey::Function(21).mac_codes().is_empty());
        assert!(NamedKey::Menu.mac_codes().is_empty());
        for number in 1..=20 {
            assert_eq!(NamedKey::Function(number).mac_codes().len(), 1);
        }
        assert_eq!(Modifier::Command.windows_vks(), [0x5B, 0x5C]);
        assert_eq!(Modifier::Shift.windows_vks(), [0xA0, 0xA1]);
    }
}

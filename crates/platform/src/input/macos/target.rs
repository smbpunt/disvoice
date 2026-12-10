//! Pure decision of the macOS tap: what it watches and the effect of
//! each received event, testable without system permission.

use disvoice_client_core::{
    InputBinding, InputError, InputEvent, ModifierKey, Modifiers, MouseButton,
};
use objc2_core_graphics::{CGEventFlags, CGEventMask, CGEventType};

use super::super::keymap::{self, Modifier, Target};
use super::super::layer::{KeyChars, Layer, find_char};

/// Right button number for macOS (`RightMouse*` events).
pub(super) const RIGHT_BUTTON: i64 = 1;

/// What the tap watches, in macOS terms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum MacTarget {
    /// Key codes, with the layout layer that carries the
    /// chosen character (named key: always without modifier).
    Keys(Vec<(u16, Layer)>),
    /// Lone modifier.
    Flag(CGEventFlags),
    /// Mouse button (macOS number: 1 right, 2 middle, 3 and 4
    /// side buttons).
    Mouse(i64),
}

impl MacTarget {
    /// Target of the chosen key; a character key is looked up
    /// on `layout`, the active layout.
    pub(super) fn of(binding: &InputBinding, layout: &[KeyChars]) -> Result<Self, InputError> {
        Ok(
            match keymap::target(binding).ok_or(InputError::InvalidKey)? {
                Target::Named(key) => match key.mac_codes() {
                    [] => return Err(InputError::InvalidKey),
                    codes => Self::Keys(codes.iter().map(|&code| (code, Layer::Base)).collect()),
                },
                Target::Char(single) => match find_char(layout, single) {
                    found if found.is_empty() => return Err(InputError::InvalidKey),
                    found => Self::Keys(found),
                },
                Target::Modifier(modifier) => Self::Flag(match modifier {
                    Modifier::Control => CGEventFlags::MaskControl,
                    Modifier::Alt => CGEventFlags::MaskAlternate,
                    Modifier::Shift => CGEventFlags::MaskShift,
                    Modifier::Command => CGEventFlags::MaskCommand,
                }),
                Target::Mouse(button) => Self::Mouse(match button {
                    MouseButton::Right => RIGHT_BUTTON,
                    MouseButton::Middle => 2,
                    MouseButton::Back => 3,
                    MouseButton::Forward => 4,
                }),
            },
        )
    }

    /// Events to receive.
    pub(super) fn mask(&self) -> CGEventMask {
        let kinds: &[CGEventType] = match self {
            Self::Keys(_) => &[CGEventType::KeyDown, CGEventType::KeyUp],
            Self::Flag(_) => &[CGEventType::FlagsChanged],
            Self::Mouse(RIGHT_BUTTON) => &[CGEventType::RightMouseDown, CGEventType::RightMouseUp],
            Self::Mouse(_) => &[CGEventType::OtherMouseDown, CGEventType::OtherMouseUp],
        };
        kinds.iter().fold(0, |mask, kind| mask | (1 << kind.0))
    }

    /// What to read again of the real state to know whether the key is
    /// still held.
    pub(super) fn probe(&self) -> Probe {
        match self {
            Self::Keys(keys) => Probe::Keys(keys.iter().map(|&(code, _)| code).collect()),
            Self::Flag(flag) => Probe::Flag(*flag),
            Self::Mouse(button) => Probe::Button(*button),
        }
    }

    /// The keyboard asks for the "Input Monitoring" permission.
    pub(super) fn needs_permission(&self) -> bool {
        !matches!(self, Self::Mouse(_))
    }
}

/// Real state to read again for the release safety net.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Probe {
    /// One of these keys.
    Keys(Vec<u16>),
    /// This modifier.
    Flag(CGEventFlags),
    /// This mouse button.
    Button(i64),
}

/// Received event, reduced to what matters for the decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Seen {
    Key {
        code: u16,
        down: bool,
        /// Held modifiers.
        held: Modifiers,
    },
    Flags(CGEventFlags),
    Mouse {
        button: i64,
        down: bool,
        /// Held modifiers.
        held: Modifiers,
    },
    /// The system disabled the tap (timeout, secure input).
    Lost,
}

/// Effect of an event on the followed key, and the key's layer
/// (which fixes the modifiers a shortcut requires).
pub(super) fn decide(target: &MacTarget, seen: Seen) -> Option<(InputEvent, Layer)> {
    let event = |down| {
        if down {
            InputEvent::Pressed
        } else {
            InputEvent::Released
        }
    };
    match (target, seen) {
        (_, Seen::Lost) => Some((InputEvent::Released, Layer::Base)),
        (MacTarget::Keys(keys), Seen::Key { code, down, .. }) => keys
            .iter()
            .find(|(wanted, _)| *wanted == code)
            .map(|&(_, layer)| (event(down), layer)),
        (MacTarget::Flag(flag), Seen::Flags(flags)) => {
            Some((event(flags.contains(*flag)), Layer::Base))
        }
        (MacTarget::Mouse(wanted), Seen::Mouse { button, down, .. }) if button == *wanted => {
            Some((event(down), Layer::Base))
        }
        _ => None,
    }
}

/// Held modifiers from an event's flags (Ctrl, Option,
/// Shift, Cmd; the other flags, caps lock or "fn",
/// do not count).
pub(super) fn modifiers_of(flags: CGEventFlags) -> Modifiers {
    Modifiers::from_keys(
        [
            (CGEventFlags::MaskControl, ModifierKey::Control),
            (CGEventFlags::MaskAlternate, ModifierKey::Alt),
            (CGEventFlags::MaskShift, ModifierKey::Shift),
            (CGEventFlags::MaskCommand, ModifierKey::Command),
        ]
        .into_iter()
        .filter(|(flag, _)| flags.contains(*flag))
        .map(|(_, key)| key),
    )
}

/// Modifiers held during the event, if it carries any.
pub(super) fn held(seen: Seen) -> Modifiers {
    match seen {
        Seen::Key { held, .. } | Seen::Mouse { held, .. } => held,
        Seen::Flags(flags) => modifiers_of(flags),
        Seen::Lost => Modifiers::NONE,
    }
}

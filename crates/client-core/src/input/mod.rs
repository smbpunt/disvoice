//! Push-to-talk key (F100, F102) and microphone and headset shortcuts
//! (F143 to F145): the chosen key and shortcuts ([`shortcut`]), the
//! boundary with each system's own listener ([`InputListener`],
//! implemented by `crates/platform`), the state of the keys that open the
//! microphone, priority speaker key included (F432), shared without a lock
//! with the processing thread ([`MicKeys`]), and the presses on the
//! shortcuts ([`InputSink`]).

#[cfg(test)]
mod fake;
mod keys;
mod line;
mod shortcut;
mod watch;

use serde::{Deserialize, Serialize};

use crate::i18n::{InputLabel, Lang, NamedKey};

#[cfg(all(test, feature = "audio"))]
pub(crate) use fake::FakeInput;
#[cfg(feature = "audio")]
pub(crate) use keys::KeyPosition;
pub use keys::{KeyState, MicKeys};
#[cfg(feature = "share")]
pub(crate) use line::{ChosenKeys, HeldKey, taken_by, taken_text};
pub use line::{ShortcutAction, ShortcutLine};
pub use shortcut::{KeyboardStyle, ModifierKey, Modifiers, Shortcut, ShortcutError, Shortcuts};
pub use watch::{InputSink, Refusals, WatchList};

/// Maximum length of a key name.
const MAX_KEY_NAME: usize = 24;

/// Mouse button usable as a key (F100). The left click is not one of
/// them: it is used for everything else in the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    /// Clic droit.
    Right,
    /// Middle click (wheel).
    Middle,
    /// "Previous" side button.
    Back,
    /// "Next" side button.
    Forward,
}

/// Name of a keyboard key: the one the interface gives ("f13",
/// "a", "é", "space"...), or a lone modifier ("ctrl", "alt",
/// "shift", "cmd"), lowercase, at most 24 characters, with no space
/// or "+" (no combination, F100).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct KeyName(String);

impl KeyName {
    /// Valide un nom de touche.
    pub fn new(name: &str) -> Result<Self, InputError> {
        let name = name.to_lowercase();
        let valid = !name.is_empty()
            && name.chars().count() <= MAX_KEY_NAME
            && (name == "+" || !name.contains('+'))
            && name.chars().all(|c| !c.is_whitespace() && !c.is_control());
        if valid {
            Ok(Self(name))
        } else {
            Err(InputError::InvalidKey)
        }
    }

    /// Name of the key.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for KeyName {
    type Error = InputError;

    fn try_from(name: String) -> Result<Self, InputError> {
        Self::new(&name)
    }
}

impl From<KeyName> for String {
    fn from(name: KeyName) -> String {
        name.0
    }
}

/// Key held to speak, chosen by the user (F100, F432): a keyboard key or a
/// mouse button, never a combination.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type", content = "name")]
pub enum InputBinding {
    /// Keyboard key.
    Key(KeyName),
    /// Bouton de souris.
    Mouse(MouseButton),
}

impl InputBinding {
    /// Label in French ("F13", "Espace", "Clic du milieu"...),
    /// for the debug export, which is not translated (F189);
    /// the interface uses [`Self::text`].
    pub fn label(&self) -> String {
        self.text(Lang::Fr)
    }

    /// Label shown in the interface language.
    pub fn text(&self, lang: Lang) -> String {
        match self {
            Self::Key(name) => key_label(name.as_str(), lang),
            Self::Mouse(button) => InputLabel::Mouse(*button).text(lang).to_owned(),
        }
    }
}

fn key_label(name: &str, lang: Lang) -> String {
    let named = match name {
        "space" => NamedKey::Space,
        "enter" => NamedKey::Enter,
        "tab" => NamedKey::Tab,
        "backspace" => NamedKey::Backspace,
        "ctrl" => NamedKey::Control,
        "alt" => NamedKey::Alt,
        "shift" => NamedKey::Shift,
        "cmd" => NamedKey::Command,
        // Short keys ("a", "f13") in capitals, the others with
        // an initial capital: the name comes from the system, not from a
        // catalogue.
        _ if name.chars().count() <= 3 => return name.to_uppercase(),
        _ => {
            let mut chars = name.chars();
            return chars
                .next()
                .map(|first| first.to_ascii_uppercase().to_string() + chars.as_str())
                .unwrap_or_default();
        }
    };
    InputLabel::Key(named).text(lang).to_owned()
}

/// Movement of the tracked key, as the system listener reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputEvent {
    /// Key pressed (automatic repeats have no effect).
    Pressed,
    /// Key released.
    Released,
}

/// Push-to-talk key error.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InputError {
    /// Key name refused (empty, too long, combination).
    #[error("invalid key")]
    InvalidKey,
    /// The system refuses key listening (missing permission).
    #[error("key listening not allowed by the system")]
    PermissionDenied,
    /// No key listening on this system.
    #[error("no key listening on this system")]
    Unavailable,
}

/// Global listening of the push-to-talk key and of the shortcuts, specific to
/// each system (F101, F145): it sees them when another application
/// has focus, and does not swallow them.
///
/// Contract: nothing must stay pressed without listening. The implementation
/// writes [`InputEvent::Released`] for each line into the received
/// [`InputSink`] ([`InputSink::release_all`]) at any end or loss of the listening
/// (permission removed, hook disabled by the system...) and in
/// [`InputListener::unwatch`], and writes nothing more into that [`InputSink`]
/// afterwards.
///
/// Push-to-talk and priority speaker: each press and release of the key,
/// modifiers ignored (F100). Shortcut: "pressed" when its key goes down with
/// exactly its modifiers, "released" when it comes back up.
pub trait InputListener: Send {
    /// Tracks `list` in place of what was tracked until then, writing into
    /// `sink`; returns the refused lines (the others are tracked).
    fn watch(&mut self, list: &WatchList, sink: InputSink) -> Refusals;

    /// Ne suit plus rien.
    fn unwatch(&mut self);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F100: a single key, no combination; the name is normalised.
    #[test]
    fn key_names_are_single_keys() {
        assert_eq!(KeyName::new("F13").unwrap().as_str(), "f13");
        assert_eq!(KeyName::new("+").unwrap().as_str(), "+");
        // Clavier AZERTY.
        assert_eq!(KeyName::new("É").unwrap().as_str(), "é");
        assert_eq!(KeyName::new("²").unwrap().as_str(), "²");
        for refused in ["", "ctrl+a", "a b", "\u{7}", &"x".repeat(25)] {
            assert_eq!(
                KeyName::new(refused),
                Err(InputError::InvalidKey),
                "{refused}"
            );
        }
    }

    #[test]
    fn bindings_round_trip_and_reject_invalid_names() {
        for binding in [
            InputBinding::Key(KeyName::new("f13").unwrap()),
            InputBinding::Mouse(MouseButton::Back),
        ] {
            let text = serde_json::to_string(&binding).unwrap();
            assert_eq!(
                serde_json::from_str::<InputBinding>(&text).unwrap(),
                binding
            );
        }
        assert!(
            serde_json::from_str::<InputBinding>("{\"type\":\"key\",\"name\":\"a+b\"}").is_err()
        );
        assert!(
            serde_json::from_str::<InputBinding>("{\"type\":\"mouse\",\"name\":\"left\"}").is_err()
        );
    }

    #[test]
    fn labels_are_readable() {
        let key = |name| InputBinding::Key(KeyName::new(name).unwrap()).label();
        assert_eq!(key("f13"), "F13");
        assert_eq!(key("a"), "A");
        assert_eq!(key("space"), "Espace");
        assert_eq!(key("capslock"), "Capslock");
        assert_eq!(key("é"), "É");
        assert_eq!(key("shift"), "Maj");
        assert_eq!(
            InputBinding::Mouse(MouseButton::Middle).label(),
            "Clic du milieu"
        );
    }
}

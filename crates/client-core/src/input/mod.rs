//! Touche de push-to-talk (F100, F102) et raccourcis du micro et du casque
//! (F143 à F145) : la touche et les raccourcis choisis ([`shortcut`]), la
//! frontière avec l'écoute propre à chaque système ([`InputListener`],
//! implémentée par `crates/platform`), l'état de la touche, partagé sans
//! verrou avec le thread de traitement ([`KeyState`]), et les appuis sur
//! les raccourcis ([`InputSink`]).

#[cfg(test)]
mod fake;
mod shortcut;
mod watch;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::i18n::{InputLabel, Lang, NamedKey};

#[cfg(all(test, feature = "audio"))]
pub(crate) use fake::FakeInput;
pub use shortcut::{
    KeyboardStyle, ModifierKey, Modifiers, Shortcut, ShortcutAction, ShortcutError, ShortcutLine,
    Shortcuts,
};
#[cfg(feature = "share")]
pub(crate) use shortcut::{taken_by, taken_text};
pub use watch::{InputSink, Refusals, WatchList};

/// Longueur maximale d'un nom de touche.
const MAX_KEY_NAME: usize = 24;

/// Bouton de souris utilisable comme touche (F100). Le clic gauche n'en
/// fait pas partie : il sert à tout le reste de l'interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    /// Clic droit.
    Right,
    /// Clic du milieu (molette).
    Middle,
    /// Bouton latéral « précédent ».
    Back,
    /// Bouton latéral « suivant ».
    Forward,
}

/// Nom d'une touche du clavier : celui que donne l'interface (« f13 »,
/// « a », « é », « space »…), ou un modificateur seul (« ctrl », « alt »,
/// « shift », « cmd »), en minuscules, 24 caractères au plus, sans espace
/// ni « + » (pas de combinaison, F100).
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

    /// Nom de la touche.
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

/// Touche de push-to-talk choisie par l'utilisateur (F100) : une touche du
/// clavier ou un bouton de souris, jamais une combinaison.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type", content = "name")]
pub enum InputBinding {
    /// Touche du clavier.
    Key(KeyName),
    /// Bouton de souris.
    Mouse(MouseButton),
}

impl InputBinding {
    /// Libellé en français (« F13 », « Espace », « Clic du milieu »…),
    /// pour l'export de débogage, qui n'est pas traduit (F189) ;
    /// l'interface prend [`Self::text`].
    pub fn label(&self) -> String {
        self.text(Lang::Fr)
    }

    /// Libellé affiché dans la langue de l'interface.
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
        // Touches courtes (« a », « f13 ») en capitales, les autres avec
        // une capitale initiale : le nom vient du système, pas d'un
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

/// Mouvement de la touche suivie, tel que l'écoute du système le rapporte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputEvent {
    /// Touche enfoncée (les répétitions automatiques sont sans effet).
    Pressed,
    /// Touche relâchée.
    Released,
}

/// Position de la touche lue par le thread de traitement.
#[cfg_attr(not(feature = "audio"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyPosition {
    Up,
    Down,
}

/// État de la touche suivie, partagé entre l'écoute du système, qui
/// l'écrit, et le thread de traitement audio, qui le lit à chaque bloc de
/// 10 ms : un simple atomique, sans verrou ni allocation.
#[derive(Debug, Clone, Default)]
pub struct KeyState(Arc<AtomicBool>);

impl KeyState {
    /// Nouvel état, touche relâchée.
    pub fn new() -> Self {
        Self::default()
    }

    /// Prend en compte un appui ou un relâchement.
    pub fn apply(&self, event: InputEvent) {
        let down = match event {
            InputEvent::Pressed => true,
            InputEvent::Released => false,
        };
        self.0.store(down, Ordering::Release);
    }

    /// La touche est-elle enfoncée ? Lecture pour les écoutes du système
    /// (leur garde-fou et leurs tests) ; l'audio lit la position.
    pub fn is_down(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    #[cfg_attr(not(feature = "audio"), allow(dead_code))]
    pub(crate) fn position(&self) -> KeyPosition {
        if self.is_down() {
            KeyPosition::Down
        } else {
            KeyPosition::Up
        }
    }
}

/// Erreur de la touche de push-to-talk.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InputError {
    /// Nom de touche refusé (vide, trop long, combinaison).
    #[error("touche invalide")]
    InvalidKey,
    /// Le système refuse l'écoute des touches (autorisation manquante).
    #[error("lecture des touches non autorisée par le système")]
    PermissionDenied,
    /// Pas d'écoute des touches sur ce système.
    #[error("pas d'écoute des touches sur ce système")]
    Unavailable,
}

/// Écoute globale de la touche de push-to-talk et des raccourcis, propre à
/// chaque système (F101, F145) : elle les voit quand une autre application
/// a le focus, et ne les avale pas.
///
/// Contrat : rien ne doit rester enfoncé sans écoute. L'implémentation
/// écrit [`InputEvent::Released`] pour chaque ligne dans l'[`InputSink`]
/// reçu ([`InputSink::release_all`]) à toute fin ou perte de l'écoute
/// (autorisation retirée, crochet désactivé par le système…) et dans
/// [`InputListener::unwatch`], et n'écrit plus rien dans cet [`InputSink`]
/// ensuite.
///
/// Push-to-talk : chaque appui et relâchement de la touche, modificateurs
/// ignorés (F100). Raccourci : « appuyé » quand sa touche s'enfonce avec
/// exactement ses modificateurs, « relâché » quand elle remonte.
pub trait InputListener: Send {
    /// Suit `list` à la place de ce qui l'était jusque-là, en écrivant dans
    /// `sink` ; rend les lignes refusées (les autres sont suivies).
    fn watch(&mut self, list: &WatchList, sink: InputSink) -> Refusals;

    /// Ne suit plus rien.
    fn unwatch(&mut self);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F100 : une seule touche, sans combinaison ; le nom est normalisé.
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

    #[test]
    fn the_key_state_follows_the_events() {
        let key = KeyState::new();
        assert_eq!(key.position(), KeyPosition::Up);
        let shared = key.clone();
        shared.apply(InputEvent::Pressed);
        shared.apply(InputEvent::Pressed);
        assert_eq!(key.position(), KeyPosition::Down);
        assert!(key.is_down());
        shared.apply(InputEvent::Released);
        assert_eq!(key.position(), KeyPosition::Up);
        assert!(!key.is_down());
    }
}

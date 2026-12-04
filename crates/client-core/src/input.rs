//! Touche de push-to-talk (F100, F102) : la touche choisie, la frontière
//! avec l'écoute propre à chaque système ([`InputListener`], implémentée
//! par `crates/platform`) et l'état de la touche, partagé sans verrou avec
//! le thread de traitement ([`KeyState`]).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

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

impl MouseButton {
    fn label(self) -> &'static str {
        match self {
            Self::Right => "Clic droit",
            Self::Middle => "Clic du milieu",
            Self::Back => "Souris : précédent",
            Self::Forward => "Souris : suivant",
        }
    }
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
    /// Libellé affiché : « F13 », « Espace », « Clic du milieu »…
    pub fn label(&self) -> String {
        match self {
            Self::Key(name) => key_label(name.as_str()),
            Self::Mouse(button) => button.label().to_owned(),
        }
    }
}

fn key_label(name: &str) -> String {
    match name {
        "space" => "Espace".to_owned(),
        "enter" => "Entrée".to_owned(),
        "tab" => "Tab".to_owned(),
        "backspace" => "Retour arrière".to_owned(),
        "ctrl" => "Ctrl".to_owned(),
        "alt" => "Alt".to_owned(),
        "shift" => "Maj".to_owned(),
        "cmd" => "Cmd".to_owned(),
        // Touches courtes (« a », « f13 ») en capitales, les autres avec
        // une capitale initiale.
        _ if name.chars().count() <= 3 => name.to_uppercase(),
        _ => {
            let mut chars = name.chars();
            chars
                .next()
                .map(|first| first.to_ascii_uppercase().to_string() + chars.as_str())
                .unwrap_or_default()
        }
    }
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

/// Écoute globale de la touche de push-to-talk, propre à chaque système
/// (F101) : elle voit la touche quand une autre application a le focus, et
/// ne l'avale pas.
///
/// Contrat : la touche ne doit jamais rester enfoncée sans écoute.
/// L'implémentation écrit [`InputEvent::Released`] dans le [`KeyState`]
/// reçu à toute fin ou perte de l'écoute (autorisation retirée, crochet
/// désactivé par le système…) et dans [`InputListener::unwatch`], et
/// n'écrit plus rien dans ce [`KeyState`] ensuite.
pub trait InputListener: Send {
    /// Suit `binding` à la place de la touche suivie jusque-là : chaque
    /// appui et relâchement est écrit dans `key`.
    fn watch(&mut self, binding: &InputBinding, key: KeyState) -> Result<(), InputError>;

    /// Ne suit plus aucune touche.
    fn unwatch(&mut self);
}

/// Écoute de test : le test appuie et relâche à la main, ou fait refuser
/// l'écoute.
#[cfg(test)]
#[derive(Clone, Default)]
pub(crate) struct FakeInput {
    shared: Arc<std::sync::Mutex<FakeInputState>>,
}

#[cfg(test)]
#[derive(Default)]
struct FakeInputState {
    watched: Option<(InputBinding, KeyState)>,
    refusal: Option<InputError>,
}

#[cfg(test)]
impl FakeInput {
    /// Écoute qui refuse toujours, avec cette erreur.
    pub(crate) fn refusing(error: InputError) -> Self {
        let fake = Self::default();
        fake.state().refusal = Some(error);
        fake
    }

    fn state(&self) -> std::sync::MutexGuard<'_, FakeInputState> {
        self.shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Touche suivie.
    pub(crate) fn watched(&self) -> Option<InputBinding> {
        self.state()
            .watched
            .as_ref()
            .map(|(binding, _)| binding.clone())
    }

    /// Fait refuser (ou accepter) les prochaines écoutes.
    #[cfg_attr(not(feature = "audio"), allow(dead_code))]
    pub(crate) fn set_refusal(&self, refusal: Option<InputError>) {
        self.state().refusal = refusal;
    }

    /// Le système retire l'écoute en cours (autorisation révoquée) : la
    /// touche est relâchée, comme le contrat l'exige.
    pub(crate) fn lose(&self) {
        if let Some((_, key)) = self.state().watched.take() {
            key.apply(InputEvent::Released);
        }
    }

    /// Appuie (ou relâche) la touche suivie, comme le ferait le système.
    pub(crate) fn send(&self, event: InputEvent) {
        if let Some((_, key)) = &self.state().watched {
            key.apply(event);
        }
    }
}

#[cfg(test)]
impl InputListener for FakeInput {
    fn watch(&mut self, binding: &InputBinding, key: KeyState) -> Result<(), InputError> {
        let mut state = self.state();
        if let Some(error) = &state.refusal {
            return Err(error.clone());
        }
        state.watched = Some((binding.clone(), key));
        Ok(())
    }

    fn unwatch(&mut self) {
        self.lose();
    }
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

    #[test]
    fn the_fake_listener_writes_the_watched_key() {
        let mut fake = FakeInput::default();
        let key = KeyState::new();
        let binding = InputBinding::Mouse(MouseButton::Forward);
        fake.watch(&binding, key.clone()).unwrap();
        assert_eq!(fake.watched(), Some(binding));
        fake.send(InputEvent::Pressed);
        assert_eq!(key.position(), KeyPosition::Down);
        fake.unwatch();
        assert_eq!(fake.watched(), None);
        assert_eq!(key.position(), KeyPosition::Up, "relâchée à l'arrêt");

        let mut refusing = FakeInput::refusing(InputError::PermissionDenied);
        let refused = refusing.watch(&InputBinding::Mouse(MouseButton::Right), key);
        assert_eq!(refused, Err(InputError::PermissionDenied));
    }
}

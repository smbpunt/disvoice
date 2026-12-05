//! Ce que l'écoute du système suit ([`WatchList`]) et où elle écrit
//! ([`InputSink`]) : l'état de la touche de push-to-talk, lu par la chaîne
//! audio, et un appui par raccourci, transmis au moteur de l'application.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::mpsc;

use super::shortcut::{Shortcut, ShortcutAction, ShortcutLine};
use super::{InputBinding, InputError, InputEvent, KeyState};

/// Touches et raccourcis à suivre en même temps.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WatchList {
    /// Touche de push-to-talk (F100), suivie appuyée ou relâchée.
    pub push_to_talk: Option<InputBinding>,
    /// Raccourci du micro (F143), un appui à la fois.
    pub mic: Option<Shortcut>,
    /// Raccourci du casque (F143), un appui à la fois.
    pub deafen: Option<Shortcut>,
}

impl WatchList {
    /// Rien à suivre ?
    pub fn is_empty(&self) -> bool {
        self.push_to_talk.is_none() && self.mic.is_none() && self.deafen.is_none()
    }

    /// Raccourci suivi d'une action.
    pub fn shortcut(&self, action: ShortcutAction) -> Option<&Shortcut> {
        match action {
            ShortcutAction::ToggleMic => self.mic.as_ref(),
            ShortcutAction::ToggleDeafen => self.deafen.as_ref(),
        }
    }

    /// Raccourcis à suivre, avec leur action.
    pub fn shortcuts(&self) -> impl Iterator<Item = (ShortcutAction, &Shortcut)> {
        ShortcutAction::ALL
            .into_iter()
            .filter_map(|action| Some((action, self.shortcut(action)?)))
    }

    /// Lignes suivies.
    pub fn lines(&self) -> impl Iterator<Item = ShortcutLine> {
        ShortcutLine::ALL.into_iter().filter(|line| match line {
            ShortcutLine::PushToTalk => self.push_to_talk.is_some(),
            ShortcutLine::Toggle(action) => self.shortcut(*action).is_some(),
        })
    }
}

/// Lignes que l'écoute n'a pas pu suivre, avec la raison ; les autres
/// sont suivies.
pub type Refusals = Vec<(ShortcutLine, InputError)>;

/// Où l'écoute écrit : la position de la touche de push-to-talk, et les
/// appuis sur les raccourcis. Un raccourci tenu (répétition automatique du
/// clavier, ou plusieurs « appuyé » de suite) ne compte qu'une fois, jusqu'à
/// son relâchement.
#[derive(Debug, Clone)]
pub struct InputSink {
    key: KeyState,
    /// Raccourci tenu, par action (micro, casque).
    held: Arc<[AtomicBool; 2]>,
    hits: mpsc::UnboundedSender<ShortcutAction>,
}

impl InputSink {
    /// Écrit dans `key` pour le push-to-talk ; les appuis sur les
    /// raccourcis arrivent dans le récepteur rendu.
    pub fn new(key: KeyState) -> (Self, mpsc::UnboundedReceiver<ShortcutAction>) {
        let (hits, received) = mpsc::unbounded_channel();
        let sink = Self {
            key,
            held: Arc::new([AtomicBool::new(false), AtomicBool::new(false)]),
            hits,
        };
        (sink, received)
    }

    /// Prend en compte un appui ou un relâchement de la ligne.
    pub fn apply(&self, line: ShortcutLine, event: InputEvent) {
        match line {
            ShortcutLine::PushToTalk => self.key.apply(event),
            ShortcutLine::Toggle(action) => {
                let down = event == InputEvent::Pressed;
                let was_down = self.held(action).swap(down, Ordering::AcqRel);
                if down && !was_down {
                    // Récepteur fermé : moteur arrêté, l'appui se perd.
                    let _ = self.hits.send(action);
                }
            }
        }
    }

    /// La ligne est-elle tenue ? Lecture pour le garde-fou des écoutes du
    /// système.
    pub fn is_down(&self, line: ShortcutLine) -> bool {
        match line {
            ShortcutLine::PushToTalk => self.key.is_down(),
            ShortcutLine::Toggle(action) => self.held(action).load(Ordering::Acquire),
        }
    }

    /// Fin de l'écoute : tout est relâché.
    pub fn release_all(&self) {
        for line in ShortcutLine::ALL {
            self.apply(line, InputEvent::Released);
        }
    }

    fn held(&self, action: ShortcutAction) -> &AtomicBool {
        match action {
            ShortcutAction::ToggleMic => &self.held[0],
            ShortcutAction::ToggleDeafen => &self.held[1],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{KeyName, Modifiers, MouseButton};

    /// F145 : un raccourci tenu ne compte qu'une fois par appui, même si
    /// le système répète l'appui tant que la touche est tenue.
    #[test]
    fn a_held_shortcut_counts_once_per_press() {
        let (sink, mut hits) = InputSink::new(KeyState::new());
        let mic = ShortcutLine::Toggle(ShortcutAction::ToggleMic);
        for _ in 0..3 {
            sink.apply(mic, InputEvent::Pressed);
        }
        assert!(sink.is_down(mic));
        assert_eq!(hits.try_recv(), Ok(ShortcutAction::ToggleMic));
        assert!(hits.try_recv().is_err(), "un seul appui");
        sink.apply(mic, InputEvent::Released);
        sink.apply(mic, InputEvent::Pressed);
        assert_eq!(hits.try_recv(), Ok(ShortcutAction::ToggleMic));
        sink.release_all();
        assert!(!sink.is_down(mic));
        assert!(hits.try_recv().is_err(), "relâcher n'est pas un appui");
    }

    /// Le push-to-talk écrit sa position, sans appui transmis.
    #[test]
    fn the_push_to_talk_writes_its_position() {
        let key = KeyState::new();
        let (sink, mut hits) = InputSink::new(key.clone());
        sink.apply(ShortcutLine::PushToTalk, InputEvent::Pressed);
        assert!(key.is_down() && sink.is_down(ShortcutLine::PushToTalk));
        sink.release_all();
        assert!(!key.is_down());
        assert!(hits.try_recv().is_err());
    }

    #[test]
    fn the_list_names_its_lines() {
        assert!(WatchList::default().is_empty());
        let list = WatchList {
            push_to_talk: Some(InputBinding::Mouse(MouseButton::Back)),
            mic: None,
            deafen: Shortcut::new(
                InputBinding::Key(KeyName::new("d").unwrap()),
                Modifiers::NONE,
            )
            .ok(),
        };
        assert!(!list.is_empty());
        assert_eq!(
            list.lines().collect::<Vec<_>>(),
            [
                ShortcutLine::PushToTalk,
                ShortcutLine::Toggle(ShortcutAction::ToggleDeafen)
            ]
        );
    }
}

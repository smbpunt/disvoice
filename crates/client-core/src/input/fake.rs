//! Écoute de test : le test appuie et relâche à la main, ou fait refuser
//! l'écoute.

use std::sync::{Arc, Mutex, MutexGuard};

use super::{
    InputBinding, InputError, InputEvent, InputListener, InputSink, Refusals, ShortcutLine,
    WatchList,
};

/// Écoute de test, partagée entre le moteur et le test.
#[derive(Clone, Default)]
pub(crate) struct FakeInput {
    shared: Arc<Mutex<FakeInputState>>,
}

#[derive(Default)]
struct FakeInputState {
    watched: Option<(WatchList, InputSink)>,
    refusal: Option<InputError>,
}

impl FakeInput {
    /// Écoute qui refuse toujours toutes les lignes, avec cette erreur.
    pub(crate) fn refusing(error: InputError) -> Self {
        let fake = Self::default();
        fake.state().refusal = Some(error);
        fake
    }

    fn state(&self) -> MutexGuard<'_, FakeInputState> {
        self.shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Touche de push-to-talk suivie.
    pub(crate) fn watched(&self) -> Option<InputBinding> {
        self.state()
            .watched
            .as_ref()
            .and_then(|(list, _)| list.push_to_talk.clone())
    }

    /// Tout ce qui est suivi.
    pub(crate) fn watching(&self) -> Option<WatchList> {
        self.state().watched.as_ref().map(|(list, _)| list.clone())
    }

    /// Fait refuser (ou accepter) les prochaines écoutes.
    #[cfg_attr(not(feature = "audio"), allow(dead_code))]
    pub(crate) fn set_refusal(&self, refusal: Option<InputError>) {
        self.state().refusal = refusal;
    }

    /// Le système retire l'écoute en cours (autorisation révoquée) : tout
    /// est relâché, comme le contrat l'exige.
    pub(crate) fn lose(&self) {
        if let Some((_, sink)) = self.state().watched.take() {
            sink.release_all();
        }
    }

    /// Appuie (ou relâche) la touche de push-to-talk suivie, comme le
    /// ferait le système.
    pub(crate) fn send(&self, event: InputEvent) {
        self.send_line(ShortcutLine::PushToTalk, event);
    }

    /// Appuie (ou relâche) une ligne suivie, comme le ferait le système.
    pub(crate) fn send_line(&self, line: ShortcutLine, event: InputEvent) {
        if let Some((list, sink)) = &self.state().watched
            && list.lines().any(|watched| watched == line)
        {
            sink.apply(line, event);
        }
    }
}

impl InputListener for FakeInput {
    fn watch(&mut self, list: &WatchList, sink: InputSink) -> Refusals {
        self.lose();
        let mut state = self.state();
        if let Some(error) = &state.refusal {
            return list.lines().map(|line| (line, error.clone())).collect();
        }
        state.watched = Some((list.clone(), sink));
        Refusals::new()
    }

    fn unwatch(&mut self) {
        self.lose();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{KeyState, MouseButton, ShortcutAction, Shortcuts};

    #[test]
    fn the_fake_listener_writes_the_watched_lines() {
        let mut fake = FakeInput::default();
        let key = KeyState::new();
        let (sink, mut hits) = InputSink::new(key.clone());
        let binding = InputBinding::Mouse(MouseButton::Forward);
        let list = WatchList {
            push_to_talk: Some(binding.clone()),
            mic: Shortcuts::default().mic,
            deafen: None,
        };
        assert_eq!(fake.watch(&list, sink.clone()), Refusals::new());
        assert_eq!(fake.watched(), Some(binding));
        fake.send(InputEvent::Pressed);
        assert!(key.is_down());
        fake.send_line(
            ShortcutLine::Toggle(ShortcutAction::ToggleMic),
            InputEvent::Pressed,
        );
        assert_eq!(hits.try_recv(), Ok(ShortcutAction::ToggleMic));
        // Le casque n'est pas suivi : rien.
        fake.send_line(
            ShortcutLine::Toggle(ShortcutAction::ToggleDeafen),
            InputEvent::Pressed,
        );
        assert!(hits.try_recv().is_err());
        fake.unwatch();
        assert_eq!(fake.watching(), None);
        assert!(!key.is_down(), "relâchée à l'arrêt");

        let mut refusing = FakeInput::refusing(InputError::PermissionDenied);
        assert_eq!(
            refusing.watch(&list, sink),
            vec![
                (ShortcutLine::PushToTalk, InputError::PermissionDenied),
                (
                    ShortcutLine::Toggle(ShortcutAction::ToggleMic),
                    InputError::PermissionDenied
                ),
            ]
        );
    }
}

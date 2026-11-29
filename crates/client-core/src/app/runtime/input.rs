//! Écoute de la touche de push-to-talk (F101, F103) : le modèle dit quelle
//! touche suivre, ce module la confie à l'écoute du système, qui écrit son
//! état dans le [`KeyState`] lu par la chaîne audio. Couche fine autour
//! d'une [`InputListener`].

use crate::app::model::KeyRequest;
use crate::audio::{InputBinding, InputError, InputEvent, InputListener, KeyState};

/// Écoute de la touche, démarrée seulement quand le modèle le demande.
pub(super) struct InputDriver {
    /// Écoute du système ; aucune là où le push-to-talk n'existe pas.
    listener: Option<Box<dyn InputListener>>,
    key: KeyState,
    watched: Option<InputBinding>,
    /// Demande dont l'écoute a été refusée : pas de nouvel essai avant une
    /// autre saisie.
    refused: Option<KeyRequest>,
}

impl InputDriver {
    pub(super) fn new(listener: Option<Box<dyn InputListener>>) -> Self {
        Self {
            listener,
            key: KeyState::new(),
            watched: None,
            refused: None,
        }
    }

    /// État de la touche, à donner à la chaîne audio.
    pub(super) fn key(&self) -> KeyState {
        self.key.clone()
    }

    /// Suit la touche demandée (ou plus aucune) ; rend le résultat d'une
    /// nouvelle écoute, s'il y en a eu une. Une touche refusée n'est
    /// retentée qu'à une nouvelle saisie (autre tentative).
    pub(super) fn reconcile(
        &mut self,
        wanted: Option<&KeyRequest>,
    ) -> Option<Result<(), InputError>> {
        let Some(request) = wanted else {
            self.stop();
            self.refused = None;
            return None;
        };
        if self.watched.as_ref() == Some(&request.binding) || self.refused.as_ref() == Some(request)
        {
            return None;
        }
        self.stop();
        let result = match self.listener.as_mut() {
            Some(listener) => listener.watch(&request.binding, self.key.clone()),
            None => Err(InputError::Unavailable),
        };
        match &result {
            Ok(()) => {
                self.watched = Some(request.binding.clone());
                self.refused = None;
            }
            Err(_) => self.refused = Some(request.clone()),
        }
        Some(result)
    }

    /// Arrête l'écoute, puis écrit « relâché » : dans cet ordre, un appui
    /// tardif de l'ancienne écoute ne peut pas laisser la touche enfoncée.
    fn stop(&mut self) {
        if self.watched.take().is_some()
            && let Some(listener) = self.listener.as_mut()
        {
            listener.unwatch();
        }
        self.key.apply(InputEvent::Released);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{FakeInput, KeyPosition, MouseButton};

    fn request(button: MouseButton, attempt: u64) -> KeyRequest {
        KeyRequest {
            binding: InputBinding::Mouse(button),
            attempt,
        }
    }

    #[test]
    fn the_wanted_key_is_watched_then_released() {
        let (back, middle) = (
            request(MouseButton::Back, 0),
            request(MouseButton::Middle, 1),
        );
        let fake = FakeInput::default();
        let mut driver = InputDriver::new(Some(Box::new(fake.clone())));
        assert_eq!(driver.reconcile(None), None);
        assert_eq!(driver.reconcile(Some(&back)), Some(Ok(())));
        assert_eq!(fake.watched(), Some(back.binding.clone()));
        assert_eq!(driver.reconcile(Some(&back)), None);
        fake.send(InputEvent::Pressed);
        assert_eq!(driver.key().position(), KeyPosition::Down);
        assert_eq!(driver.reconcile(Some(&middle)), Some(Ok(())));
        assert_eq!(fake.watched(), Some(middle.binding.clone()));
        assert_eq!(driver.key().position(), KeyPosition::Up);
        // Plus de touche à suivre, en plein appui : relâchée.
        fake.send(InputEvent::Pressed);
        assert_eq!(driver.reconcile(None), None);
        assert_eq!(fake.watched(), None);
        assert_eq!(driver.key().position(), KeyPosition::Up);
    }

    /// F103 : sans écoute (système sans implémentation, autorisation
    /// refusée), le refus est rapporté une fois par saisie.
    #[test]
    fn a_refused_watch_is_reported_once_per_attempt() {
        let back = request(MouseButton::Back, 0);
        let mut none = InputDriver::new(None);
        assert_eq!(
            none.reconcile(Some(&back)),
            Some(Err(InputError::Unavailable))
        );
        assert_eq!(none.reconcile(Some(&back)), None);
        assert_eq!(none.reconcile(None), None);
        assert_eq!(
            none.reconcile(Some(&back)),
            Some(Err(InputError::Unavailable))
        );

        let fake = FakeInput::refusing(InputError::PermissionDenied);
        let mut driver = InputDriver::new(Some(Box::new(fake.clone())));
        assert_eq!(
            driver.reconcile(Some(&back)),
            Some(Err(InputError::PermissionDenied))
        );
        assert_eq!(driver.reconcile(Some(&back)), None);
        // Autorisation accordée puis même touche saisie de nouveau :
        // l'écoute est retentée et réussit.
        fake.set_refusal(None);
        let again = request(MouseButton::Back, 1);
        assert_eq!(driver.reconcile(Some(&again)), Some(Ok(())));
        assert_eq!(fake.watched(), Some(again.binding));
    }
}

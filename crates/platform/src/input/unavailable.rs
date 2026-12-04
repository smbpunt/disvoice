//! Écoute des touches d'un système sans implémentation (F129) : toujours
//! indisponible, sans jamais paniquer.

use disvoice_client_core::{InputBinding, InputError, InputListener, KeyState};

/// Écoute qui refuse toute touche.
pub(crate) struct Unavailable;

impl InputListener for Unavailable {
    fn watch(&mut self, _binding: &InputBinding, _key: KeyState) -> Result<(), InputError> {
        Err(InputError::Unavailable)
    }

    fn unwatch(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_client_core::{KeyName, MouseButton};

    /// F129 : « indisponible », pour toute touche, sans paniquer.
    #[test]
    fn every_key_is_unavailable() {
        let mut listener = Unavailable;
        for binding in [
            InputBinding::Key(KeyName::new("f13").unwrap()),
            InputBinding::Mouse(MouseButton::Middle),
        ] {
            assert_eq!(
                listener.watch(&binding, KeyState::new()),
                Err(InputError::Unavailable)
            );
        }
        listener.unwatch();
        listener.unwatch();
    }
}

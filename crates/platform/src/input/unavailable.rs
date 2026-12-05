//! Écoute des touches d'un système sans implémentation (F129) : toujours
//! indisponible, sans jamais paniquer.

use disvoice_client_core::{InputError, InputListener, InputSink, Refusals, WatchList};

/// Écoute qui refuse toute ligne.
pub(crate) struct Unavailable;

impl InputListener for Unavailable {
    fn watch(&mut self, list: &WatchList, _sink: InputSink) -> Refusals {
        list.lines()
            .map(|line| (line, InputError::Unavailable))
            .collect()
    }

    fn unwatch(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_client_core::{
        InputBinding, KeyName, KeyState, MouseButton, ShortcutLine, Shortcuts,
    };

    /// F129 : « indisponible », pour toute touche et tout raccourci, sans
    /// paniquer.
    #[test]
    fn every_line_is_unavailable() {
        let mut listener = Unavailable;
        for binding in [
            InputBinding::Key(KeyName::new("f13").unwrap()),
            InputBinding::Mouse(MouseButton::Middle),
        ] {
            let shortcuts = Shortcuts::default();
            let list = WatchList {
                push_to_talk: Some(binding),
                mic: shortcuts.mic,
                deafen: shortcuts.deafen,
            };
            let (sink, _hits) = InputSink::new(KeyState::new());
            let refusals = listener.watch(&list, sink);
            assert_eq!(refusals.len(), 3);
            assert!(refusals.contains(&(ShortcutLine::PushToTalk, InputError::Unavailable)));
            assert!(
                refusals
                    .iter()
                    .all(|(_, error)| *error == InputError::Unavailable)
            );
        }
        listener.unwatch();
        listener.unwatch();
    }
}

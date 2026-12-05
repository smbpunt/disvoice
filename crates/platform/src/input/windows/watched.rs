//! Lignes suivies sous Windows (touche de push-to-talk et raccourcis) et
//! effet de chaque saisie reçue, avec la relecture de l'état réel du
//! clavier et de la souris.

use disvoice_client_core::{InputEvent, InputSink, Modifiers, Refusals, ShortcutLine, WatchList};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

use super::super::keymap::{self, gate};
use super::super::layer::with_layer;
use super::target::{Seen, WinTarget, decide, modifiers_from, settle};

/// Une des touches est-elle enfoncée, hors `except` ? Lecture de l'état
/// réel du clavier et de la souris.
pub(super) fn any_down(codes: &[u16], except: Option<u16>) -> bool {
    codes
        .iter()
        .filter(|&&code| Some(code) != except)
        .any(|&code| {
            // SAFETY: simple lecture de l'état d'une touche.
            let state = unsafe { GetAsyncKeyState(i32::from(code)) };
            state < 0
        })
}

/// Modificateurs tenus, d'après l'état réel du clavier.
fn held_modifiers() -> Modifiers {
    modifiers_from(|code| any_down(&[code], None))
}

/// Ligne suivie.
pub(super) struct Entry {
    pub(super) line: ShortcutLine,
    pub(super) target: WinTarget,
    /// Modificateurs exigés (raccourci) ; `None` : ignorés (push-to-talk).
    modifiers: Option<Modifiers>,
}

/// Lignes suivies, et où écrire.
pub(super) struct Watched {
    pub(super) entries: Vec<Entry>,
    pub(super) sink: InputSink,
}

impl Watched {
    /// Saisie reçue par Raw Input.
    pub(super) fn on_input(&self, seen: Seen) {
        let released = match seen {
            Seen::Key { vk, .. } => Some(vk),
            Seen::Mouse { .. } => None,
        };
        for entry in &self.entries {
            let Some(event) = decide(&entry.target, seen) else {
                continue;
            };
            let others = matches!(entry.target, WinTarget::Keys(..))
                && any_down(entry.target.virtual_keys(), released);
            // Un caractère de la couche Maj exige Maj en plus.
            let required = with_layer(entry.modifiers, entry.target.layer());
            let event = settle(event, others).and_then(|event| match required {
                Some(_) if event == InputEvent::Pressed => gate(event, required, held_modifiers()),
                Some(_) | None => Some(event),
            });
            if let Some(event) = event {
                self.sink.apply(entry.line, event);
            }
        }
    }

    /// Relecture périodique : relâchement manqué par Raw Input.
    pub(super) fn check(&self) {
        for entry in &self.entries {
            if self.sink.is_down(entry.line) && !any_down(entry.target.virtual_keys(), None) {
                self.sink.apply(entry.line, InputEvent::Released);
            }
        }
    }

    /// Usages Raw Input à inscrire : clavier, souris, ou les deux.
    pub(super) fn usages(&self) -> Vec<u16> {
        let mut usages: Vec<u16> = self
            .entries
            .iter()
            .map(|entry| entry.target.usage())
            .collect();
        usages.sort_unstable();
        usages.dedup();
        usages
    }
}

/// Lignes que l'écoute peut suivre, et celles refusées (touche sans code
/// sur la disposition du clavier active).
pub(super) fn entries(list: &WatchList) -> (Vec<Entry>, Refusals) {
    let mut entries = Vec::new();
    let mut refusals = Refusals::new();
    for (line, binding, modifiers) in keymap::entries(list) {
        match WinTarget::of(binding) {
            Ok(target) => entries.push(Entry {
                line,
                target,
                modifiers,
            }),
            Err(error) => refusals.push((line, error)),
        }
    }
    (entries, refusals)
}

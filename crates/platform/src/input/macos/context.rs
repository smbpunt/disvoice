//! État partagé avec le rappel de l'écoute macOS : les lignes suivies
//! (touche de push-to-talk, raccourcis), où écrire, et le garde-fou qui
//! relâche ce que l'état réel ne voit plus enfoncé.

use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{Mutex, PoisonError};

use disvoice_client_core::{InputEvent, InputSink, Modifiers, ShortcutLine};
use objc2_core_foundation::CFMachPort;
use objc2_core_graphics::{
    CGEvent, CGEventMask, CGEventSource, CGEventSourceStateID, CGMouseButton,
    CGPreflightListenEventAccess,
};

use super::super::keymap::gate;
use super::super::layer::with_layer;
use super::target::{MacTarget, Probe, Seen, decide, held};

/// Ligne suivie.
pub(super) struct TapEntry {
    pub(super) line: ShortcutLine,
    pub(super) target: MacTarget,
    /// Modificateurs exigés (raccourci) ; `None` : ignorés (push-to-talk).
    modifiers: Option<Modifiers>,
}

impl TapEntry {
    pub(super) fn new(line: ShortcutLine, target: MacTarget, modifiers: Option<Modifiers>) -> Self {
        Self {
            line,
            target,
            modifiers,
        }
    }

    /// Effet de l'événement sur la ligne : un raccourci dont le caractère
    /// est sur la couche Maj exige Maj en plus.
    fn decide(&self, seen: Seen) -> Option<InputEvent> {
        let (event, layer) = decide(&self.target, seen)?;
        gate(event, with_layer(self.modifiers, layer), held(seen))
    }

    /// Relit l'état réel de la touche de la ligne.
    fn still_down(&self) -> bool {
        if self.target.needs_permission() && !CGPreflightListenEventAccess() {
            return false;
        }
        let state = CGEventSourceStateID::CombinedSessionState;
        match self.target.probe() {
            Probe::Keys(codes) => codes
                .iter()
                .any(|&code| CGEventSource::key_state(state, code)),
            Probe::Flag(flag) => CGEventSource::flags_state(state).contains(flag),
            Probe::Button(button) => u32::try_from(button)
                .is_ok_and(|button| CGEventSource::button_state(state, CGMouseButton(button))),
        }
    }
}

/// État partagé avec le rappel de l'écoute.
pub(super) struct TapContext {
    pub(super) entries: Vec<TapEntry>,
    /// Où écrire ; vidé à l'arrêt, sous le verrou, pour que plus rien n'y
    /// soit écrit ensuite (contrat d'`InputListener`).
    sink: Mutex<Option<InputSink>>,
    /// Port de l'écoute, pour la réactiver après une désactivation.
    pub(super) port: AtomicPtr<CFMachPort>,
}

impl TapContext {
    pub(super) fn new(entries: Vec<TapEntry>, sink: InputSink) -> Self {
        Self {
            entries,
            sink: Mutex::new(Some(sink)),
            port: AtomicPtr::new(std::ptr::null_mut()),
        }
    }

    /// Événements à recevoir : ceux de toutes les lignes.
    pub(super) fn mask(&self) -> CGEventMask {
        self.entries
            .iter()
            .fold(0, |mask, entry| mask | entry.target.mask())
    }

    pub(super) fn handle(&self, seen: Seen) {
        if seen == Seen::Lost {
            let port = self.port.load(Ordering::Acquire);
            // SAFETY: le port vit au moins aussi longtemps que ce contexte :
            // ils sont libérés ensemble par le fil de la boucle, hors de
            // tout rappel (voir `Retired`).
            if let Some(port) = unsafe { port.as_ref() } {
                CGEvent::tap_enable(port, true);
            }
        }
        let sink = self.sink.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(sink) = sink.as_ref() else {
            return;
        };
        for entry in &self.entries {
            if let Some(event) = entry.decide(seen) {
                sink.apply(entry.line, event);
            }
        }
    }

    /// Garde-fou : une ligne tenue dont la touche n'est plus enfoncée
    /// (relâchement manqué) ou dont l'autorisation a été retirée est
    /// relâchée.
    pub(super) fn check(&self) {
        let sink = self.sink.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(sink) = sink.as_ref() else {
            return;
        };
        for entry in &self.entries {
            if sink.is_down(entry.line) && !entry.still_down() {
                sink.apply(entry.line, InputEvent::Released);
            }
        }
    }

    /// Fin de l'écoute : tout est relâché, puis plus rien n'est écrit.
    pub(super) fn release(&self) {
        let mut sink = self.sink.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(sink) = sink.take() {
            sink.release_all();
        }
    }
}

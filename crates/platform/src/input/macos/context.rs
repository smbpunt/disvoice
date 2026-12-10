//! State shared with the macOS tap callback: the followed lines
//! (push-to-talk key, shortcuts), where to write, and the safety net that
//! releases whatever the real state no longer sees as pressed.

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

/// Followed line.
pub(super) struct TapEntry {
    pub(super) line: ShortcutLine,
    pub(super) target: MacTarget,
    /// Required modifiers (shortcut); `None`: ignored (push-to-talk).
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

    /// Effect of the event on the line: a shortcut whose character
    /// is on the Shift layer requires Shift in addition.
    fn decide(&self, seen: Seen) -> Option<InputEvent> {
        let (event, layer) = decide(&self.target, seen)?;
        gate(event, with_layer(self.modifiers, layer), held(seen))
    }

    /// Reads the line's real key state again.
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

/// State shared with the tap callback.
pub(super) struct TapContext {
    pub(super) entries: Vec<TapEntry>,
    /// Where to write; emptied on stop, under the lock, so that nothing is
    /// written there afterwards (`InputListener` contract).
    sink: Mutex<Option<InputSink>>,
    /// Tap port, to re-enable it after a disable.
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

    /// Events to receive: those of all lines.
    pub(super) fn mask(&self) -> CGEventMask {
        self.entries
            .iter()
            .fold(0, |mask, entry| mask | entry.target.mask())
    }

    pub(super) fn handle(&self, seen: Seen) {
        if seen == Seen::Lost {
            let port = self.port.load(Ordering::Acquire);
            // SAFETY: the port lives at least as long as this context:
            // they are freed together by the loop thread, outside
            // any callback (see `Retired`).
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

    /// Safety net: a held line whose key is no longer pressed
    /// (missed release) or whose permission was withdrawn is
    /// released.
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

    /// End of the tap: everything is released, then nothing is written anymore.
    pub(super) fn release(&self) {
        let mut sink = self.sink.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(sink) = sink.take() {
            sink.release_all();
        }
    }
}

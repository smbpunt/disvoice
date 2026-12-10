//! Lines followed on Windows (push-to-talk key and shortcuts) and
//! the effect of each received input, with the re-read of the real state of the
//! keyboard and mouse.

use disvoice_client_core::{InputEvent, InputSink, Modifiers, Refusals, ShortcutLine, WatchList};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

use super::super::keymap::{self, gate};
use super::super::layer::with_layer;
use super::target::{Seen, WinTarget, decide, modifiers_from, settle};

/// Is one of the keys pressed, except `except`? Reads the real state
/// of the keyboard and mouse.
pub(super) fn any_down(codes: &[u16], except: Option<u16>) -> bool {
    codes
        .iter()
        .filter(|&&code| Some(code) != except)
        .any(|&code| {
            // SAFETY: simple read of a key's state.
            let state = unsafe { GetAsyncKeyState(i32::from(code)) };
            state < 0
        })
}

/// Held modifiers, according to the real keyboard state.
fn held_modifiers() -> Modifiers {
    modifiers_from(|code| any_down(&[code], None))
}

/// Followed line.
pub(super) struct Entry {
    pub(super) line: ShortcutLine,
    pub(super) target: WinTarget,
    /// Required modifiers (shortcut); `None`: ignored (push-to-talk).
    modifiers: Option<Modifiers>,
}

/// Followed lines, and where to write.
pub(super) struct Watched {
    pub(super) entries: Vec<Entry>,
    pub(super) sink: InputSink,
}

impl Watched {
    /// Input received through Raw Input.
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
            // A character on the Shift layer requires Shift in addition.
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

    /// Periodic re-read: release missed by Raw Input.
    pub(super) fn check(&self) {
        for entry in &self.entries {
            if self.sink.is_down(entry.line) && !any_down(entry.target.virtual_keys(), None) {
                self.sink.apply(entry.line, InputEvent::Released);
            }
        }
    }

    /// Raw Input usages to register: keyboard, mouse, or both.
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

/// Lines the listener can follow, and those refused (key with no code
/// on the active keyboard layout).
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

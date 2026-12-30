//! What a pencil and a two-press button share: one action per press of the
//! mouse or of Enter, however long the key is held (F569, F572).

use disvoice_client_core::app::Intent;
use gpui::{
    ClickEvent, Div, InteractiveElement as _, KeyDownEvent, Stateful,
    StatefulInteractiveElement as _, Styled as _,
};

use crate::intents::Intents;
use crate::theme::Theme;
use crate::views::controls::by_tab;

/// Sends `intent` once per press, and takes the keyboard by Tab, its frame
/// then visible. The press goes no further: the row under it does nothing.
/// The key acts when it goes down, where its repeats are known; the click
/// GPUI makes of its release is left out. Only Enter: the repeats of a space
/// would be typed in the field a pencil opens.
pub(super) fn pressable(
    button: Stateful<Div>,
    intent: Intent,
    intents: &Intents,
    t: &Theme,
) -> Stateful<Div> {
    let (by_mouse, by_key) = (intents.clone(), intents.clone());
    let typed = intent.clone();
    let button = button
        .border(t.size.border)
        .cursor_pointer()
        .on_click(move |event, _, cx| {
            cx.stop_propagation();
            match event {
                ClickEvent::Mouse(_) => by_mouse.send(intent.clone()),
                ClickEvent::Keyboard(_) => {}
            }
        })
        .on_key_down(move |event: &KeyDownEvent, _, cx| {
            let key = &event.keystroke;
            if key.modifiers.modified() || key.key != "enter" {
                return;
            }
            cx.stop_propagation();
            if !event.is_held {
                by_key.send(typed.clone());
            }
        });
    by_tab(button, t)
}

//! Actions clavier et raccourcis.

use gpui::{App, KeyBinding, actions};

actions!(
    disvoice,
    [
        Backspace,
        Delete,
        Left,
        Right,
        Up,
        Down,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        Paste,
        Cut,
        Copy,
        Submit,
        FocusNext,
        FocusPrevious,
        Cancel,
        Quit,
    ]
);

/// Contexte des champs de saisie.
pub(crate) const TEXT_INPUT: &str = "TextInput";

/// Raccourcis de l'application.
pub(crate) fn bind(cx: &mut App) {
    let input = Some(TEXT_INPUT);
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, input),
        KeyBinding::new("delete", Delete, input),
        KeyBinding::new("left", Left, input),
        KeyBinding::new("right", Right, input),
        KeyBinding::new("up", Up, input),
        KeyBinding::new("down", Down, input),
        KeyBinding::new("shift-left", SelectLeft, input),
        KeyBinding::new("shift-right", SelectRight, input),
        KeyBinding::new("secondary-a", SelectAll, input),
        KeyBinding::new("home", Home, input),
        KeyBinding::new("end", End, input),
        KeyBinding::new("secondary-v", Paste, input),
        KeyBinding::new("secondary-x", Cut, input),
        KeyBinding::new("secondary-c", Copy, input),
        KeyBinding::new("enter", Submit, input),
        KeyBinding::new("tab", FocusNext, input),
        KeyBinding::new("shift-tab", FocusPrevious, input),
        KeyBinding::new("escape", Cancel, None),
        KeyBinding::new("secondary-q", Quit, None),
    ]);
    cx.on_action(|_: &Quit, cx| cx.quit());
}

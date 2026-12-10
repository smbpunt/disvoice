//! Keys of a system text field in every field (F225): moves, selection
//! and erasing by word, line and text, undo and redo. Each key only calls
//! `TextField`, which holds the rules.

use disvoice_client_core::app::{Motion, TextField};
use gpui::{Action, Context, Div, InteractiveElement as _};

use super::TextInput;
use crate::keys::{
    DeleteToLineStart, DeleteToNextWordStart, DeleteWordLeft, DeleteWordRight, End, Home,
    NextWordStart, Redo, SelectEnd, SelectHome, SelectNextWordStart, SelectTextEnd,
    SelectTextStart, SelectWordLeft, SelectWordRight, TextEnd, TextStart, Undo, WordLeft,
    WordRight,
};

impl TextInput {
    /// Listeners of the editing keys, on the element of the field.
    pub(super) fn editing_actions(&self, base: Div, cx: &mut Context<Self>) -> Div {
        let jump = |motion| move |state: &mut TextField| state.jump(motion);
        let select = |motion| move |state: &mut TextField| state.select_through(motion);
        let erase = |motion| move |state: &mut TextField| state.erase(motion);
        let base = on::<Home>(base, cx, jump(Motion::LineStart));
        let base = on::<End>(base, cx, jump(Motion::LineEnd));
        let base = on::<WordLeft>(base, cx, jump(Motion::WordStart));
        let base = on::<WordRight>(base, cx, jump(Motion::WordEnd));
        let base = on::<NextWordStart>(base, cx, jump(Motion::NextWordStart));
        let base = on::<TextStart>(base, cx, jump(Motion::TextStart));
        let base = on::<TextEnd>(base, cx, jump(Motion::TextEnd));
        let base = on::<SelectWordLeft>(base, cx, select(Motion::WordStart));
        let base = on::<SelectWordRight>(base, cx, select(Motion::WordEnd));
        let base = on::<SelectNextWordStart>(base, cx, select(Motion::NextWordStart));
        let base = on::<SelectHome>(base, cx, select(Motion::LineStart));
        let base = on::<SelectEnd>(base, cx, select(Motion::LineEnd));
        let base = on::<SelectTextStart>(base, cx, select(Motion::TextStart));
        let base = on::<SelectTextEnd>(base, cx, select(Motion::TextEnd));
        let base = on::<DeleteWordLeft>(base, cx, erase(Motion::WordStart));
        let base = on::<DeleteWordRight>(base, cx, erase(Motion::WordEnd));
        let base = on::<DeleteToNextWordStart>(base, cx, erase(Motion::NextWordStart));
        let base = on::<DeleteToLineStart>(base, cx, erase(Motion::LineStart));
        let base = on::<Undo>(base, cx, |state| {
            state.undo();
        });
        on::<Redo>(base, cx, |state| {
            state.redo();
        })
    }
}

/// Action `A` applies `edit` to the field.
fn on<A: Action>(
    base: Div,
    cx: &mut Context<TextInput>,
    edit: impl Fn(&mut TextField) + 'static,
) -> Div {
    base.on_action(cx.listener(move |this, _: &A, _, cx| this.change(cx, &edit)))
}

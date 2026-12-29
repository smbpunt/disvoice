//! The keys of the main window: those of the root, what is typed in a field,
//! and Tab between the composer and what it reaches beside it (F528).

use disvoice_client_core::app::{AppView, Field, FocusArrival, Intent, MainView};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Context, Div, Entity, Focusable as _, InteractiveElement as _, KeyDownEvent,
    ModifiersChangedEvent, Stateful, Window, div,
};

use super::Root;
use crate::keys::{Cancel, Copy, FocusNext, FocusPrevious, ROOT};
use crate::text_input::{InputEvent, TextInput};
use crate::views;

impl Root {
    /// The root element and the keys it takes: Esc, the push-to-talk key
    /// capture (F100), ← and → in the image viewer (F242).
    pub(super) fn keys(&self, view: &AppView, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("root")
            .key_context(ROOT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|root, _: &Cancel, window, cx| {
                if root.beside_the_field(window, cx) {
                    root.pending_focus = Some((root.view.focus, FocusArrival::Placed));
                    cx.notify();
                } else {
                    root.intents.send(Intent::Cancel);
                }
            }))
            // The text selected in the thread, unless a field copies its own
            // (F560).
            .on_action(cx.listener(|root, _: &Copy, _, cx| {
                if !root.chat_list.text().copy(cx) {
                    cx.propagate();
                }
            }))
            // From the window itself, Tab goes to the videos of the call view,
            // to the banner and to the queue.
            .when(tab_leaves(view), |root| {
                root.on_action(|_: &FocusNext, window, _| window.focus_next())
                    .on_action(|_: &FocusPrevious, window, _| window.focus_prev())
            })
            // Push-to-talk key capture (F100): the root has the
            // focus, it receives the keyboard.
            .when(view.captures_input(), |root| {
                root.on_key_down(cx.listener(|root, event: &KeyDownEvent, _, cx| {
                    cx.stop_propagation();
                    root.intents.send(views::settings::key_press(event));
                }))
                .on_modifiers_changed(cx.listener(
                    |root, event: &ModifiersChangedEvent, _, _| {
                        root.intents.send(views::settings::held_modifiers(event));
                    },
                ))
            })
            .when(view.viewer_takes_keys(), |root| {
                root.on_key_down(views::image_viewer::on_key(self.intents.clone()))
            })
    }

    /// Tab went from the composer to a button beside it: Escape then goes
    /// back to the composer, before closing anything.
    fn beside_the_field(&self, window: &Window, cx: &gpui::App) -> bool {
        let composer = self.view.focus == Some(Field::Composer);
        composer
            && self.view.open_select.is_none()
            && tab_leaves(&self.view)
            && !self.focus.is_focused(window)
            && !self
                .inputs
                .iter()
                .any(|input| input.read(cx).focus_handle(cx).is_focused(window))
    }

    /// Passes to the engine what the user types.
    pub(super) fn input_event(
        &mut self,
        input: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let field = input.read(cx).field();
        let leaves = field == Field::Composer && tab_leaves(&self.view) && !lists_open(&self.view);
        let intent = match event {
            // Alone in its form, the composer gives the keyboard to the banner
            // and to the queue.
            InputEvent::FocusNext if leaves => return window.focus_next(),
            InputEvent::FocusPrevious if leaves => return window.focus_prev(),
            InputEvent::Changed(text) => Intent::Edit(field, text.clone()),
            InputEvent::Submit => Intent::Submit(field),
            InputEvent::FocusNext => Intent::FocusNext(field),
            InputEvent::FocusPrevious => Intent::FocusPrevious(field),
            InputEvent::ArrowUp => Intent::ArrowUp(field),
            InputEvent::ArrowDown => Intent::ArrowDown(field),
            InputEvent::Caret(caret) => Intent::Caret(field, *caret),
            InputEvent::Format(button, selection) => Intent::Format(*button, selection.clone()),
        };
        self.intents.send(intent);
    }
}

/// Is there something for Tab, outside the fields, and nothing over it?
fn tab_leaves(view: &AppView) -> bool {
    view.reached_by_tab() && !view.covered()
}

/// Tab chooses in the list of the composer while there is one (F113, F529).
fn lists_open(view: &AppView) -> bool {
    match &view.main {
        MainView::Server(server) => server
            .chat()
            .is_some_and(|chat| !chat.composer.suggestions.is_empty()),
        MainView::Empty | MainView::Home(_) | MainView::Servers(_) | MainView::Offline(_) => false,
    }
}

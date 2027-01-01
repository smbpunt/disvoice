//! The keys of the main window: those of the root, what is typed in a field,
//! and Tab between the composer and what it reaches beside it (F528).

use disvoice_client_core::app::{AppView, Field, FocusArrival, Intent, MainView, TabGround};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Context, Div, Entity, Focusable as _, InteractiveElement as _, KeyDownEvent,
    ModifiersChangedEvent, Stateful, Window, div,
};

use super::Root;
use crate::keys::{
    ADMIN_PAGE, ADMIN_QUESTION, Cancel, Copy, FocusNext, FocusPrevious, MEMBER_CARD, ROOT,
    SERVER_PHOTO, SETTINGS_PAGE,
};
use crate::text_input::{InputEvent, TextInput};
use crate::views;

#[cfg(test)]
mod tests;

impl Root {
    /// The root element and the keys it takes: Esc, the push-to-talk key
    /// capture (F100), ← and → in the image viewer (F242).
    pub(super) fn keys(&self, view: &AppView, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("root")
            .key_context(ROOT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|root, _: &Cancel, window, cx| {
                // A row being dragged stays where it is, and nothing closes
                // (F578, F581).
                if root.list_moves.give_up(window, cx) {
                    return;
                }
                if root.role_moves.give_up(window, cx) {
                    return;
                }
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
            // From the window itself, Tab goes to the house of a server, to the
            // videos of the call view, to the banner, to the card of the music
            // and to the queue; over the « Profil » tab (F572) and the
            // administration page (F575) too.
            .when(view.tab_moves(), |root| {
                root.on_action(cx.listener(|root, _: &FocusNext, window, cx| {
                    root.walk(Window::focus_next, window, cx);
                }))
                .on_action(cx.listener(|root, _: &FocusPrevious, window, cx| {
                    root.walk(Window::focus_prev, window, cx);
                }))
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

    /// One step of Tab in the order of the screen. In the « Profil » tab
    /// and on the administration page, what is elsewhere is stepped over; a field reached there has its whole text
    /// selected, as from the model (F276).
    fn walk(&self, step: fn(&mut Window), window: &mut Window, cx: &mut Context<Self>) {
        let Some(ground) = self.view.tab_stays_in() else {
            return step(window);
        };
        if !step_within(context(ground), step, window, cx) {
            return window.focus(&self.focus);
        }
        let reached = |input: &&Entity<TextInput>| {
            let handle = input.read(cx).focus_handle(cx);
            handle.is_focused(window)
        };
        if let Some(input) = self.inputs.iter().find(reached).cloned() {
            input.update(cx, |input, cx| input.arrive(FocusArrival::Tab, cx));
        }
    }

    /// A name changed in place was left because another field was pressed: that
    /// one keeps the keyboard.
    pub(super) fn another_field_was_pressed(&self, window: &Window, cx: &App) -> bool {
        self.inputs.iter().any(|input| {
            let input = input.read(cx);
            input.field() != Field::Rename && input.focus_handle(cx).is_focused(window)
        })
    }

    /// Tab went from the composer to a button beside it: Escape then goes
    /// back to the composer, before closing anything but what waits for a
    /// second press (F569).
    fn beside_the_field(&self, window: &Window, cx: &App) -> bool {
        let composer = self.view.focus == Some(Field::Composer);
        composer
            && !self.view.confirming
            && self.view.open_select.is_none()
            && self.view.tab_moves()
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
        let leaves =
            field == Field::Composer && self.view.reached_by_tab() && !lists_open(&self.view);
        let intent = match event {
            // Alone in its form, the composer gives the keyboard to the banner
            // and to the queue.
            InputEvent::FocusNext if leaves => return window.focus_next(),
            InputEvent::FocusPrevious if leaves => return window.focus_prev(),
            InputEvent::FocusNext if self.view.tab_stays_in().is_some() => {
                return self.walk(Window::focus_next, window, cx);
            }
            InputEvent::FocusPrevious if self.view.tab_stays_in().is_some() => {
                return self.walk(Window::focus_prev, window, cx);
            }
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

/// Key context of what keeps Tab.
fn context(ground: TabGround) -> &'static str {
    match ground {
        TabGround::Settings => SETTINGS_PAGE,
        TabGround::Admin => ADMIN_PAGE,
        TabGround::Card => MEMBER_CARD,
        TabGround::Question => ADMIN_QUESTION,
        TabGround::ServerPhoto => SERVER_PHOTO,
    }
}

/// Steps until something within `ground` has the keyboard; `false` when
/// nothing there takes it.
fn step_within(ground: &str, step: fn(&mut Window), window: &mut Window, cx: &App) -> bool {
    step(window);
    let first = window.focused(cx);
    loop {
        let contexts = window.context_stack();
        if contexts.iter().any(|at| at.contains(ground)) {
            return true;
        }
        step(window);
        if window.focused(cx) == first {
            return false;
        }
    }
}

/// Tab chooses in the list of the composer while there is one (F113, F529).
fn lists_open(view: &AppView) -> bool {
    match &view.main {
        MainView::Server(server) => server
            .chat()
            .is_some_and(|chat| chat.composer.arrows_choose()),
        MainView::Empty | MainView::Home(_) | MainView::Servers(_) | MainView::Offline(_) => false,
    }
}

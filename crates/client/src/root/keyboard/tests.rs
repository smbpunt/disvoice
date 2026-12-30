//! Tab in the settings page, really laid out by GPUI over another page, in a
//! window that is never on screen.

use disvoice_client_core::app::{ArmTarget, ConfirmView, Field, LinkHandle, LinkSite, ProfileLink};
use disvoice_theme::BuiltIn;
use gpui::{
    AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, TestAppContext, Window, div, px,
};
use tokio::sync::mpsc::unbounded_channel;

use super::step_on_the_settings_page;
use crate::intents::Intents;
use crate::keys::SETTINGS_PAGE;
use crate::text_input::TextInput;
use crate::theme;
use crate::views::widgets::{Look, confirm};

/// A page with a button, and over it the settings page when it is open: a
/// field, then a trash.
struct Pages {
    input: Entity<TextInput>,
    intents: Intents,
    open: bool,
}

impl Render for Pages {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        let link = ProfileLink {
            site: LinkSite::Github,
            handle: LinkHandle::new("alice").unwrap(),
        };
        let trash = ConfirmView {
            target: ArmTarget::for_interface_tests(link),
            armed: false,
            label: String::new(),
            question: String::new(),
            hint: String::new(),
        };
        let settings = div()
            .key_context(SETTINGS_PAGE)
            .child(self.input.clone())
            .child(confirm(&trash, Look::Trash, &self.intents, &t));
        div()
            .child(div().id("under").size(px(20.)).tab_index(0))
            .children(self.open.then_some(settings))
    }
}

/// F572: Tab goes from the field to the trash and back, never to what the
/// page hides; without anything on the page, it reaches nothing.
#[gpui::test]
fn tab_stays_on_the_settings_page(cx: &mut TestAppContext) {
    cx.update(|cx| theme::install(BuiltIn::Dark.theme().unwrap().into(), cx));
    let (pages, cx) = cx.add_window_view(|_, cx| Pages {
        input: cx.new(|cx| TextInput::new(Field::ProfileLink, cx)),
        intents: Intents::new(unbounded_channel().0),
        open: true,
    });
    cx.run_until_parked();
    let input = pages.read_with(cx, |pages, _| pages.input.clone());
    for step in [Window::focus_next, Window::focus_prev] {
        cx.update(|window, cx| {
            window.focus(&input.focus_handle(cx));
            assert!(step_on_the_settings_page(step, window, cx));
            assert!(!input.focus_handle(cx).is_focused(window), "the trash");
            assert!(step_on_the_settings_page(step, window, cx));
            assert!(input.focus_handle(cx).is_focused(window), "the field");
        });
    }
    pages.update(cx, |pages, cx| {
        pages.open = false;
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(!step_on_the_settings_page(Window::focus_next, window, cx));
    });
}

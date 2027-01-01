//! Tab in the settings and administration pages, really laid out by GPUI over another page, in a
//! window that is never on screen.

use disvoice_client_core::app::{
    AdminIntent, AdminQuestionView, AdminTab, ArmTarget, ConfirmView, Field, Intent, LinkHandle,
    LinkSite, ProfileLink, TabGround,
};
use disvoice_client_core::i18n::Lang;
use disvoice_theme::BuiltIn;
use gpui::{
    AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    KeyDownEvent, KeyUpEvent, Keystroke, ParentElement as _, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div, px,
};
use tokio::sync::mpsc::unbounded_channel;

use super::{context, step_within};
use crate::intents::Intents;
use crate::keys::{ADMIN_PAGE, SETTINGS_PAGE};
use crate::text_input::TextInput;
use crate::theme;
use crate::views::admin_nav;
use crate::views::tests::admin_channels::{Page, page, view};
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
            assert!(step_within(SETTINGS_PAGE, step, window, cx));
            assert!(!input.focus_handle(cx).is_focused(window), "the trash");
            assert!(step_within(SETTINGS_PAGE, step, window, cx));
            assert!(input.focus_handle(cx).is_focused(window), "the field");
        });
    }
    pages.update(cx, |pages, cx| {
        pages.open = false;
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(!step_within(SETTINGS_PAGE, Window::focus_next, window, cx));
    });
}

/// Enter on what has the keyboard.
fn press_enter(cx: &mut VisualTestContext) {
    let keystroke = Keystroke::parse("enter").unwrap();
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
}

/// What the column of the administration page gives to Tab, over something of the
/// server that takes the keyboard.
struct Administration {
    intents: Intents,
}

impl Render for Administration {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        div()
            .child(div().id("under").size(px(20.)).tab_index(0))
            .child(
                div()
                    .key_context(ADMIN_PAGE)
                    .child(admin_nav::back(&self.intents, Lang::Fr, &t))
                    .child(admin_nav::tabs(
                        &AdminTab::ALL,
                        AdminTab::Channels,
                        &self.intents,
                        Lang::Fr,
                        &t,
                    )),
            )
    }
}

/// F575: Tab goes from « Retour au serveur » to each tab, in the order of the
/// column, and back to it, never to what is outside the page.
#[gpui::test]
fn tab_stays_on_the_administration_page(cx: &mut TestAppContext) {
    cx.update(|cx| theme::install(BuiltIn::Dark.theme().unwrap().into(), cx));
    let (sender, mut sent) = unbounded_channel();
    let intents = Intents::new(sender);
    let (_, cx) = cx.add_window_view(|_, _| Administration { intents });
    cx.run_until_parked();
    let mut said = Vec::new();
    for _ in 0..10 {
        cx.update(|window, cx| {
            assert!(step_within(ADMIN_PAGE, Window::focus_next, window, cx));
        });
        cx.run_until_parked();
        press_enter(cx);
        let intent = sent.try_recv().expect("what has the keyboard answers");
        assert!(sent.try_recv().is_err());
        said.push(intent);
    }
    let back = Intent::Admin(AdminIntent::Close);
    assert_eq!((&said[0], &said[9]), (&back, &back));
    let tabs = said[1..9].iter().map(|intent| match intent {
        Intent::Admin(AdminIntent::ShowTab(tab)) => *tab,
        other => panic!("a tab expected, got {other:?}"),
    });
    let tabs: Vec<AdminTab> = tabs.collect();
    let in_order = [
        AdminTab::Channels,
        AdminTab::Roles,
        AdminTab::Members,
        AdminTab::Server,
        AdminTab::Gifs,
        AdminTab::Storage,
        AdminTab::LinkPreviews,
        AdminTab::Theme,
    ];
    assert_eq!(tabs, in_order);
}

/// F575, F609: under a question, Tab goes from "Annuler" to what says yes and
/// back, never to the page that is still drawn; while "yes" waits, to
/// "Annuler" alone. Escape is for the question from either.
#[gpui::test]
fn tab_stays_in_the_question(cx: &mut TestAppContext) {
    let (mut sent, cx) = page(cx, 860., view(true));
    let root = cx.update(|window, _| window.root::<Page>().flatten());
    let root = root.expect("the page");
    let yes = Intent::Admin(AdminIntent::Close);
    let cancel = || Intent::Cancel;
    for (confirm, expected) in [
        (Some(yes.clone()), [cancel(), yes, cancel()]),
        (None, [cancel(), cancel(), cancel()]),
    ] {
        root.update(cx, |page, cx| {
            page.question = Some(AdminQuestionView {
                title: "Ouvrir ?".into(),
                lines: Vec::new(),
                channels: Vec::new(),
                agree: "Ouvrir".into(),
                confirm,
            });
            cx.notify();
        });
        cx.update(|window, _| window.blur());
        cx.run_until_parked();
        for intent in expected {
            cx.update(|window, cx| {
                let ground = context(TabGround::Question);
                assert!(step_within(ground, Window::focus_next, window, cx));
            });
            cx.run_until_parked();
            press_enter(cx);
            assert_eq!(sent.try_recv().ok(), Some(intent));
            cx.simulate_keystrokes("escape");
            assert_eq!(sent.try_recv().ok(), Some(Intent::Cancel));
            assert!(sent.try_recv().is_err());
        }
    }
}

//! The pencil and the two presses really laid out and pressed by GPUI, in a
//! window that is never on screen (F568 to F570, F572). A small list stands
//! for a screen; it does what the model does with the intents it receives.

use disvoice_client_core::app::{
    ArmTarget, ChannelId, ConfirmView, EditTarget, Field, GestureIntent, Intent, LinkHandle,
    LinkSite, NameFieldView, NameView, PencilView, ProfileLink,
};
use disvoice_theme::BuiltIn;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext as _, Bounds, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, ParentElement as _, Pixels,
    Render, StatefulInteractiveElement as _, Styled as _, TestAppContext, VisualTestContext,
    Window, div, px,
};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use crate::icons;
use crate::intents::Intents;
use crate::text_input::{InputEvent, TextInput};
use crate::theme;
use crate::views::widgets::{Ground, Look, confirm, floating_menu, inline_name};

/// A row with a name and a command, then what asks twice, in a menu or not.
struct List {
    input: Entity<TextInput>,
    intents: Intents,
    editing: bool,
    error: Option<String>,
    ground: Ground,
    armed: bool,
    look: Look,
    menu: Option<bool>,
    /// The row has the room of the name in a card.
    narrow: bool,
    /// A command shares the end of the row with the trash, as in the list of
    /// the channels.
    beside: bool,
}

const COMMAND: Intent = Intent::OpenHome;

fn target() -> ArmTarget {
    let handle = LinkHandle::new("alice").unwrap();
    let site = LinkSite::Github;
    ArmTarget::for_interface_tests(ProfileLink { site, handle })
}

fn name() -> EditTarget {
    EditTarget::for_interface_tests(ChannelId::new(5).unwrap())
}

impl List {
    fn name(&self) -> NameView {
        let (target, hint) = (name(), "Renommer".to_owned());
        NameView {
            text: "Raid".into(),
            editing: self.editing.then(|| NameFieldView {
                target: target.clone(),
                error: self.error.clone(),
            }),
            pencil: Some(PencilView { target, hint }),
        }
    }

    fn confirm(&self) -> ConfirmView {
        ConfirmView {
            target: target(),
            armed: self.armed,
            label: "Vider la file".into(),
            question: "Vider ?".into(),
            hint: "Tout est perdu".into(),
        }
    }
}

impl Render for List {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        let shown = inline_name(
            div().text_size(t.text.lg).child("Raid"),
            &self.name(),
            self.input.clone().into_any_element(),
            self.ground,
            &self.intents,
            &t,
        );
        let command = div()
            .id("command")
            .debug_selector(|| "command".into())
            .size(px(30.))
            .on_click(self.intents.on_click(COMMAND));
        let asked = confirm(&self.confirm(), self.look, &self.intents, &t);
        let page = div().size_full().flex().flex_col().child(
            div()
                .debug_selector(|| "row".into())
                .flex()
                .items_center()
                .when(self.narrow, |row| row.w(px(180.)))
                .child(if self.narrow {
                    div().flex().flex_col().flex_1().min_w_0().child(shown)
                } else {
                    shown
                })
                .when(!self.narrow, |row| row.child(div().flex_1()).child(command)),
        );
        match self.menu {
            None => {
                let beside = self.beside.then(|| {
                    div()
                        .id("beside")
                        .debug_selector(|| "beside".into())
                        .size(px(20.))
                        .on_click(self.intents.on_click(COMMAND))
                });
                let end = div().flex().flex_none().children(beside).child(asked);
                page.child(div().flex().child(div().flex_1()).child(end))
            }
            Some(open) => page.when(open, |page| {
                let closed = cx.listener(|list, _, _, cx| {
                    list.menu = Some(false);
                    cx.notify();
                });
                page.child(floating_menu(
                    div()
                        .absolute()
                        .top(px(200.))
                        .w(px(200.))
                        .on_mouse_down_out(closed)
                        .child(asked),
                ))
            }),
        }
    }
}

type Rig<'a> = (
    Entity<List>,
    UnboundedReceiver<Intent>,
    &'a mut VisualTestContext,
);

/// The list, its field open and focused when `editing`.
fn list(cx: &mut TestAppContext, editing: bool, look: Look, menu: Option<bool>) -> Rig<'_> {
    cx.update(|cx| {
        theme::install(BuiltIn::Dark.theme().unwrap().into(), cx);
        crate::keys::bind(unbounded_channel().0, cx);
    });
    let (sender, sent) = unbounded_channel();
    let intents = Intents::new(sender);
    let (list, cx) = cx.add_window_view(|window, cx| {
        let input = cx.new(|cx| TextInput::new(Field::Rename, cx));
        cx.subscribe(&input, |list: &mut List, _, event, _| {
            if matches!(event, InputEvent::Submit) {
                list.intents.send(Intent::Submit(Field::Rename));
            }
        })
        .detach();
        if editing {
            window.focus(&input.focus_handle(cx));
        }
        List {
            input,
            intents,
            editing,
            error: None,
            ground: Ground::Page,
            armed: false,
            look,
            menu,
            narrow: false,
            beside: false,
        }
    });
    cx.run_until_parked();
    (list, sent, cx)
}

/// What was sent since; the list then does what the model would.
fn sent(
    list: &Entity<List>,
    sent: &mut UnboundedReceiver<Intent>,
    cx: &mut VisualTestContext,
) -> Vec<Intent> {
    let intents: Vec<Intent> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
    list.update(cx, |list, cx| {
        for intent in &intents {
            match intent {
                Intent::Gesture(GestureIntent::EditName(_)) => list.editing = true,
                Intent::Gesture(GestureIntent::LeaveName(_)) => list.editing = false,
                Intent::Gesture(GestureIntent::Arm(_)) => list.armed = true,
                Intent::Gesture(GestureIntent::Disarm(_)) => list.armed = false,
                _ => {}
            }
        }
        cx.notify();
    });
    cx.run_until_parked();
    intents
}

fn leave() -> Intent {
    Intent::Gesture(GestureIntent::LeaveName(name()))
}

fn arm() -> Intent {
    Intent::Gesture(GestureIntent::Arm(target()))
}

fn disarm() -> Intent {
    Intent::Gesture(GestureIntent::Disarm(target()))
}

/// Where an element was last drawn: GPUI does not forget one that is gone.
fn bounds(cx: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(name).expect(name)
}

fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = bounds(cx, name).center();
    cx.simulate_click(at, Modifiers::none());
}

fn enter(cx: &mut VisualTestContext, is_held: bool) {
    let keystroke = Keystroke::parse("enter").unwrap();
    cx.simulate_event(KeyDownEvent { keystroke, is_held });
}

fn release(cx: &mut VisualTestContext) {
    let keystroke = Keystroke::parse("enter").unwrap();
    cx.simulate_event(KeyUpEvent { keystroke });
}

/// F568: a press in the void leaves the field; one in the field does not.
#[gpui::test]
fn a_press_in_the_void_leaves_the_field(cx: &mut TestAppContext) {
    let (list, mut out, cx) = list(cx, true, Look::Trash, None);
    click(cx, "name-field");
    assert!(sent(&list, &mut out, cx).is_empty());
    cx.simulate_click(gpui::point(px(700.), px(500.)), Modifiers::none());
    assert_eq!(sent(&list, &mut out, cx), [leave()]);
}

/// F568: a press on a command leaves the field first, then runs the command,
/// although the screen is drawn again, without the field, in between.
#[gpui::test]
fn a_press_on_a_command_leaves_then_runs_it(cx: &mut TestAppContext) {
    let (list, mut out, cx) = list(cx, true, Look::Trash, None);
    let at = bounds(cx, "command").center();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    assert_eq!(sent(&list, &mut out, cx), [leave()]);
    list.read_with(cx, |list, _| assert!(!list.editing));
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    assert_eq!(sent(&list, &mut out, cx), [COMMAND]);
}

/// F568: the row has the same height with the name, the field and a refusal,
/// and what follows the name does not move under the pointer.
#[gpui::test]
fn the_row_keeps_its_height(cx: &mut TestAppContext) {
    let (list, _out, cx) = list(cx, false, Look::Trash, None);
    let row = bounds(cx, "row").size.height;
    let below = bounds(cx, "confirm").top();
    list.update(cx, |list, cx| {
        list.editing = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(bounds(cx, "row").size.height, row);
    list.update(cx, |list, cx| {
        list.error = Some("Ce pseudo est déjà pris.".into());
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(bounds(cx, "row").size.height, row);
    assert_eq!(bounds(cx, "confirm").top(), below);
    let (field, reason) = (bounds(cx, "name-field"), bounds(cx, "name-refusal"));
    assert!(reason.top() > field.center().y);
}

/// A refusal shows in what is already over the page, where GPUI would refuse
/// another layer: under the field.
#[gpui::test]
fn a_refusal_shows_in_a_floating_card(cx: &mut TestAppContext) {
    let (list, _out, cx) = list(cx, true, Look::Trash, None);
    list.update(cx, |list, cx| {
        list.ground = Ground::Floating;
        list.error = Some("Ce pseudo est déjà pris.".into());
        cx.notify();
    });
    cx.run_until_parked();
    let (field, reason) = (bounds(cx, "name-field"), bounds(cx, "name-refusal"));
    assert!(reason.top() >= field.center().y);
}

/// F572: Tab reaches the pencil, Enter opens the field, and the same press,
/// held, does not submit it; the next one does, once.
#[gpui::test]
fn a_held_enter_opens_the_field_and_does_not_submit_it(cx: &mut TestAppContext) {
    let (list, mut out, cx) = list(cx, false, Look::Trash, None);
    cx.update(|window, _| window.focus_next());
    enter(cx, false);
    let edit = Intent::Gesture(GestureIntent::EditName(name()));
    assert_eq!(sent(&list, &mut out, cx), [edit]);
    let input = list.read_with(cx, |list, _| list.input.clone());
    cx.update(|window, cx| window.focus(&input.focus_handle(cx)));
    cx.run_until_parked();
    for _ in 0..20 {
        enter(cx, true);
    }
    release(cx);
    assert!(sent(&list, &mut out, cx).is_empty());
    enter(cx, false);
    enter(cx, true);
    release(cx);
    assert_eq!(sent(&list, &mut out, cx), [Intent::Submit(Field::Rename)]);
}

/// F569: Enter held on a trash asks once and confirms nothing; the frame of
/// the keyboard is a border that is always there.
#[gpui::test]
fn a_held_enter_presses_a_trash_once(cx: &mut TestAppContext) {
    let (list, mut out, cx) = list(cx, false, Look::Trash, None);
    let before = bounds(cx, "confirm");
    cx.update(|window, _| {
        window.focus_next();
        window.focus_next();
    });
    enter(cx, false);
    assert_eq!(sent(&list, &mut out, cx), [arm()]);
    for _ in 0..40 {
        enter(cx, true);
    }
    release(cx);
    assert!(sent(&list, &mut out, cx).is_empty());
    enter(cx, false);
    release(cx);
    assert_eq!(sent(&list, &mut out, cx), [arm()]);
    assert_eq!(bounds(cx, "confirm").size, before.size);
}

/// F569: the question shows on the left of the check, and the second click at
/// the same place is on the same button; a press elsewhere gives it up.
#[gpui::test]
fn the_question_is_on_the_left_of_the_check(cx: &mut TestAppContext) {
    let (list, mut out, cx) = list(cx, false, Look::Trash, None);
    assert!(cx.debug_bounds("question").is_none());
    click(cx, "confirm");
    assert_eq!(sent(&list, &mut out, cx), [arm()]);
    let (question, check) = (bounds(cx, "question"), bounds(cx, "confirm"));
    assert!(question.right() <= check.left());
    click(cx, "confirm");
    assert_eq!(sent(&list, &mut out, cx), [arm()]);
    click(cx, "command");
    assert_eq!(sent(&list, &mut out, cx), [disarm(), COMMAND]);
    list.read_with(cx, |list, _| assert!(!list.armed));
}

/// F569: the second press is where the first one was, whatever is on the left:
/// the trash holds the right end of its row, and a named button keeps its
/// width.
#[gpui::test]
fn the_second_press_is_at_the_same_place(cx: &mut TestAppContext) {
    for look in [Look::Trash, Look::Named] {
        let (list, mut out, cx) = list(cx, false, look, None);
        let rest = bounds(cx, "confirm");
        let edge = rest.origin + gpui::point(rest.size.width - px(2.), px(2.));
        for _ in 0..2 {
            cx.simulate_click(edge, Modifiers::none());
            assert_eq!(sent(&list, &mut out, cx), [arm()], "{look:?}");
            assert_eq!(bounds(cx, "confirm"), rest, "{look:?}");
        }
    }
}

/// F587: in a card, the field stays in the room of the name.
#[gpui::test]
fn the_field_of_a_card_takes_no_more_than_its_room(cx: &mut TestAppContext) {
    let (list, _out, cx) = list(cx, true, Look::Trash, None);
    list.update(cx, |list, cx| {
        list.ground = Ground::Floating;
        list.narrow = true;
        cx.notify();
    });
    for error in [None, Some("Ce pseudo est déjà pris.".to_owned())] {
        list.update(cx, |list, cx| {
            list.error = error;
            cx.notify();
        });
        cx.run_until_parked();
        let (row, field) = (bounds(cx, "row"), bounds(cx, "name-field"));
        assert!(row.contains(&field.center()));
        assert!(field.right() <= row.right(), "{field:?} in {row:?}");
        assert!(field.size.width > px(80.), "{field:?}");
    }
}

/// F569: what is on the left of an armed trash does not move between the press
/// on it and its release: the question goes at the release only, and the
/// command runs.
#[gpui::test]
fn a_command_beside_an_armed_trash_runs(cx: &mut TestAppContext) {
    let (list, mut out, cx) = list(cx, false, Look::Trash, None);
    list.update(cx, |list, cx| {
        (list.armed, list.beside) = (true, true);
        cx.notify();
    });
    cx.run_until_parked();
    let before = bounds(cx, "beside");
    cx.simulate_mouse_down(before.center(), MouseButton::Left, Modifiers::none());
    assert!(sent(&list, &mut out, cx).is_empty());
    assert_eq!(bounds(cx, "beside"), before);
    cx.simulate_mouse_up(before.center(), MouseButton::Left, Modifiers::none());
    assert_eq!(sent(&list, &mut out, cx), [disarm(), COMMAND]);
    assert!(
        bounds(cx, "beside").left() > before.left(),
        "room given back"
    );
}

/// F570: the menu is still open after the first press on its entry, its text
/// changed; a press out of the menu closes it, and gives the entry up.
#[gpui::test]
fn the_menu_stays_open_after_the_first_press(cx: &mut TestAppContext) {
    let (list, mut out, cx) = list(cx, false, Look::Entry, Some(true));
    click(cx, "confirm");
    assert_eq!(sent(&list, &mut out, cx), [arm()]);
    click(cx, "confirm");
    assert_eq!(sent(&list, &mut out, cx), [arm()]);
    list.read_with(cx, |list, _| assert_eq!(list.menu, Some(true)));
    click(cx, "command");
    assert_eq!(sent(&list, &mut out, cx), [disarm(), COMMAND]);
    list.read_with(cx, |list, _| assert_eq!(list.menu, Some(false)));
}

/// F570: the button with a name, the entry with an icon and the icon followed by a text take their
/// two presses at the same place.
#[gpui::test]
fn a_named_button_and_an_icon_ask_in_place(cx: &mut TestAppContext) {
    for look in [
        Look::Named,
        Look::IconEntry(icons::KICK),
        Look::Icon(icons::KICK),
    ] {
        let (list, mut out, cx) = list(cx, false, look, None);
        let at = bounds(cx, "confirm").center();
        for _ in 0..2 {
            cx.simulate_click(at, Modifiers::none());
            assert_eq!(sent(&list, &mut out, cx), [arm()], "{look:?}");
        }
        let asks = cx.debug_bounds("question").is_some();
        assert_eq!(asks, matches!(look, Look::Icon(_)), "{look:?}");
    }
}

/// F568 to F570: pencil, trash and red check are drawn by the two components
/// only, except the actions of a message; the tick of a box (F604) is not that
/// check.
#[test]
fn no_view_draws_its_own_pencil_or_trash() {
    for (name, code) in super::outbound::sources() {
        let drawn = ["icons::PENCIL", "icons::TRASH", "icons::CHECK"];
        let tick = |icon| icon == "icons::CHECK" && name.ends_with("views/check_list.rs");
        let drawn = drawn.iter().any(|icon| code.contains(icon) && !tick(*icon));
        let allowed = ["widgets/inline_name.rs", "widgets/confirm.rs", "tests/"];
        assert!(
            !drawn || allowed.iter().any(|at| name.contains(at)),
            "{name}"
        );
    }
}

/// F572: Tab in the « Profil » tab never goes under the page, and Escape gives
/// up what waits before it goes back to the composer.
#[test]
fn tab_and_escape_know_the_gestures() {
    let keyboard = include_str!("../../root/keyboard.rs");
    let walk = super::section(keyboard, "fn walk(", "\n    }");
    assert!(walk.contains("step_within(context(ground), step, window, cx)"));
    let beside = super::section(keyboard, "fn beside_the_field(", "\n    }");
    assert!(beside.contains("!self.view.confirming"));
    // Another field pressed keeps the keyboard, the name closed or awaiting
    // its answer.
    let root = include_str!("../../root.rs");
    assert!(root.contains("self.name_left = self.view.focus == Some(Field::Rename);"));
    assert!(root.contains("name_left && self.another_field_was_pressed(window, cx)"));
    assert!(include_str!("../settings.rs").contains(".key_context(SETTINGS_PAGE)"));
}

//! The parts of the administration page that several tabs share, really laid
//! out by GPUI in the panel of the page, 860 pixels wide, in a window that is
//! never on screen: what is pressed, by the mouse and by the keyboard, Escape,
//! and nothing cut.

use std::rc::Rc;

use disvoice_client_core::app::{
    AdminIntent, AdminQuestionView, ChangedChannelView, ChangedChannelsView, CheckListView,
    CheckRowView, CheckState, Intent, NamedColor, PillView, RoleId, SelectId,
};
use disvoice_client_core::i18n::Lang;
use gpui::{
    Div, KeyUpEvent, Keystroke, Modifiers, ParentElement as _, Styled as _, TestAppContext,
    VisualTestContext, div, point, px,
};

use super::admin_channels::{LONG, Page, Rig, bounds, page, view, within};
use crate::views::check_list::{Beside, check_list, check_rows};
use crate::views::color_choice::color_choice;
use crate::views::role_pill::role_pill;
use crate::views::{Ctx, Pen};

/// The narrowest window (F576).
pub(super) const NARROW: f32 = 860.;

pub(super) fn change(cx: &mut VisualTestContext, change: impl FnOnce(&mut Page)) {
    let root = cx.update(|window, _| window.root::<Page>().flatten());
    root.expect("the page").update(cx, |page, cx| {
        change(page);
        cx.notify();
    });
    cx.run_until_parked();
}

/// The page with this part in its panel, which is over the list.
pub(super) fn shown(cx: &mut TestAppContext, part: impl Fn(&Ctx) -> Div + 'static) -> Rig<'_> {
    let (sent, cx) = page(cx, NARROW, view(false));
    change(cx, |page| page.part = Some(Rc::new(part)));
    (sent, cx)
}

/// An intent that names what was pressed.
pub(super) fn pressed(name: &str) -> Intent {
    Intent::Admin(AdminIntent::Fold(SelectId::new(name.to_owned())))
}

/// What was sent, but for the trashes given up by a press elsewhere.
pub(super) fn taken((sent, _): &mut Rig) -> Vec<Intent> {
    std::iter::from_fn(|| sent.try_recv().ok())
        .filter(|intent| !matches!(intent, Intent::Gesture(_)))
        .collect()
}

/// A key pressed then let go: a button answers when it goes up.
fn key(cx: &mut VisualTestContext, name: &str) {
    cx.simulate_keystrokes(name);
    let keystroke = Keystroke::parse(name).unwrap();
    cx.simulate_event(KeyUpEvent { keystroke });
}

/// What Enter then Space send on each stop of Tab, from the first in the window
/// back to it; Escape, on each, reaches the page once and nothing else.
pub(super) fn walk(rig: &mut Rig) -> Vec<Intent> {
    let mut said = Vec::new();
    rig.1.update(|window, _| window.focus_next());
    let first = rig.1.update(|window, cx| window.focused(cx));
    assert!(first.is_some(), "Tab reaches something");
    loop {
        rig.1.run_until_parked();
        key(rig.1, "enter");
        let by_enter = taken(rig);
        key(rig.1, "space");
        assert_eq!(taken(rig), by_enter);
        key(rig.1, "escape");
        assert_eq!(taken(rig), [Intent::Cancel], "after {by_enter:?}");
        said.extend(by_enter);
        rig.1.update(|window, _| window.focus_next());
        if rig.1.update(|window, cx| window.focused(cx)) == first {
            return said;
        }
    }
}

/// These elements are whole in the panel, itself whole in the window.
pub(super) fn all_within(cx: &mut VisualTestContext, names: &[&'static str]) {
    let panel = bounds(cx, "settings");
    assert!(panel.left() >= px(0.) && panel.right() <= px(NARROW));
    for name in names {
        within(bounds(cx, name), panel, name);
    }
}

pub(super) fn click(rig: &mut Rig, name: &'static str) -> Vec<Intent> {
    let at = bounds(rig.1, name).center();
    rig.1.simulate_click(at, Modifiers::none());
    taken(rig)
}

fn row(label: &str, state: CheckState) -> CheckRowView {
    CheckRowView {
        label: label.into(),
        color: Some(NamedColor::Blue),
        state,
    }
}

fn rows() -> Vec<CheckRowView> {
    vec![
        row("off", CheckState::Off(pressed("tick"))),
        row("held", CheckState::Held(LONG.into())),
        row("on", CheckState::On(pressed("untick"))),
        row(LONG, CheckState::Off(pressed("long"))),
    ]
}

fn list(unfolded: bool) -> CheckListView {
    CheckListView {
        id: SelectId::new("write"),
        title: LONG.into(),
        value: LONG.into(),
        rows: unfolded.then(rows),
    }
}

fn beside(ctx: &Ctx) -> Beside {
    Beside {
        value: ctx.theme.color.text,
        origin: None,
    }
}

/// F604: Tab goes from the setting to each box that can be pressed, never to a
/// greyed one; folded, the setting is alone.
#[gpui::test]
fn the_keyboard_ticks_the_boxes(cx: &mut TestAppContext) {
    for unfolded in [false, true] {
        let mut cx = cx.clone();
        let mut rig = shown(&mut cx, move |ctx| {
            check_list(&list(unfolded), beside(ctx), Pen::from(ctx))
        });
        let mut said = walk(&mut rig);
        said.retain(|intent| matches!(intent, Intent::Admin(AdminIntent::Fold(_))));
        let mut expected = vec![list(false).fold()];
        if unfolded {
            expected.extend(["tick", "untick", "long"].map(pressed));
        }
        assert_eq!(said, expected);
        assert_eq!(rig.1.debug_bounds("check-write-on").is_some(), unfolded);
    }
}

/// F598, F604: the mouse does the same; a greyed box does nothing, and its
/// reason is under its name, however long.
#[gpui::test]
fn the_mouse_ticks_the_boxes(cx: &mut TestAppContext) {
    let mut rig = shown(cx, |ctx| {
        // The rows alone, as the rights of a role are.
        div()
            .child(check_list(&list(true), beside(ctx), Pen::from(ctx)))
            .child(check_rows("rights", &rows(), Pen::from(ctx)))
    });
    assert_eq!(click(&mut rig, "check-list-write"), [list(true).fold()]);
    for list in ["write", "rights"] {
        for (name, sent) in [
            ("off", Some("tick")),
            ("held", None),
            ("on", Some("untick")),
        ] {
            let row = format!("check-{list}-{name}").leak();
            let expected: Vec<Intent> = sent.map(pressed).into_iter().collect();
            assert_eq!(click(&mut rig, row), expected, "{row}");
        }
    }
    let long: &'static str = format!("check-write-{LONG}").leak();
    all_within(
        rig.1,
        &[
            "check-list-write",
            "check-write-off",
            "check-write-held",
            long,
        ],
    );
    let height = |cx: &mut VisualTestContext, name| bounds(cx, name).size.height;
    let line = height(rig.1, "check-write-off");
    assert!(height(rig.1, "check-write-held") > line, "the reason wraps");
    assert!(height(rig.1, long) > line, "the name wraps");
}

fn pill(name: &str, removable: bool) -> PillView {
    PillView {
        id: RoleId::new(4).unwrap(),
        label: name.into(),
        color: NamedColor::Violet,
        remove: removable.then(|| ("Retirer".to_owned(), pressed(name))),
    }
}

/// F594, F616: the cross of a pill, by the keyboard and by the mouse; none
/// where the role cannot be taken away; a long name leaves it whole.
#[gpui::test]
fn a_pill_and_its_cross(cx: &mut TestAppContext) {
    let mut rig = shown(cx, |ctx| {
        let pen = Pen::from(ctx);
        div()
            .flex()
            .flex_wrap()
            .child(role_pill("short", &pill("Raid", true), pen))
            .child(role_pill("fixed", &pill("Raid", false), pen))
            .child(role_pill("long", &pill(LONG, true), pen))
    });
    let mut said = walk(&mut rig);
    said.retain(|intent| matches!(intent, Intent::Admin(AdminIntent::Fold(_))));
    assert_eq!(said, ["Raid", LONG].map(pressed));
    assert_eq!(click(&mut rig, "pill-remove-short"), [pressed("Raid")]);
    assert_eq!(click(&mut rig, "pill-short"), []);
    assert!(rig.1.debug_bounds("pill-remove-fixed").is_none());
    all_within(rig.1, &["pill-short", "pill-fixed", "pill-long"]);
    let (pill, cross) = (
        bounds(rig.1, "pill-long"),
        bounds(rig.1, "pill-remove-long"),
    );
    within(cross, pill, "cross");
    assert!(cross.size.width >= px(20.), "{cross:?}");
}

/// F592: the nine colours, each reached by Tab and pressed.
#[gpui::test]
fn the_nine_colours_are_chosen(cx: &mut TestAppContext) {
    let pick = |color: NamedColor| pressed(color.name(Lang::En));
    let mut rig = shown(cx, move |ctx| {
        color_choice("color", NamedColor::Pink, pick, Lang::Fr, Pen::from(ctx))
    });
    let mut said = walk(&mut rig);
    said.retain(|intent| matches!(intent, Intent::Admin(AdminIntent::Fold(_))));
    assert_eq!(said, NamedColor::ALL.map(pick));
    for color in NamedColor::ALL {
        let name: &'static str = format!("color-{color:?}").leak();
        assert_eq!(click(&mut rig, name), [pick(color)]);
        all_within(rig.1, &[name]);
    }
}

/// Channels that open, then as many kept for less time.
fn changed(rows: usize) -> Vec<ChangedChannelsView> {
    let row = ChangedChannelView {
        name: LONG.into(),
        before: "Aujourd'hui : Admin seulement".into(),
        after: format!("Ensuite : {LONG}"),
    };
    let part = |heading: Option<&str>| ChangedChannelsView {
        heading: heading.map(str::to_owned),
        rows: vec![row.clone(); rows],
        more: Some("et 12 autres canaux".into()),
        leaving: heading.map(str::to_owned),
    };
    vec![part(None), part(Some(LONG))]
}

fn question(lines: usize, ready: bool) -> AdminQuestionView {
    AdminQuestionView {
        title: LONG.into(),
        lines: vec![LONG.into(); lines],
        channels: changed(lines),
        agree: "Ouvrir".into(),
        confirm: ready.then(|| pressed("yes")),
    }
}

/// F596, F609: at 860 pixels, the window is whole in the page and its buttons
/// in sight, however long its text; a press beside it is reported, one in it
/// is not, and nothing under it is reached.
#[gpui::test]
fn the_question_is_over_the_page(cx: &mut TestAppContext) {
    let mut rig = page(cx, NARROW, view(true));
    for lines in [1, 60] {
        change(rig.1, |page| page.question = Some(question(lines, true)));
        let window = bounds(rig.1, "admin-question");
        assert!(window.left() >= px(0.) && window.right() <= px(NARROW));
        assert!(window.top() >= px(0.) && window.bottom() <= px(600.));
        for name in ["question-cancel", "question-agree"] {
            let button = bounds(rig.1, name);
            within(button, window, name);
            assert!(button.bottom() <= window.bottom(), "{lines}: {name}");
        }
        // A long name wraps in the window.
        let channel = bounds(rig.1, "question-channel");
        assert!(channel.left() >= window.left() && channel.right() <= window.right());
        assert!(channel.size.height > px(0.));
        assert_eq!(click(&mut rig, "question-agree"), [pressed("yes")]);
        assert_eq!(click(&mut rig, "question-cancel"), [Intent::Cancel]);
        let inside = window.origin + point(px(8.), px(8.));
        rig.1.simulate_click(inside, Modifiers::none());
        assert_eq!(taken(&mut rig), []);
        // Over a button of the settings that are under it.
        assert_eq!(click(&mut rig, "close-settings"), [Intent::DismissOutside]);
    }
    change(rig.1, |page| page.question = Some(question(1, false)));
    assert_eq!(click(&mut rig, "question-agree"), [], "it waits");
    change(rig.1, |page| page.question = None);
    assert_eq!(click(&mut rig, "close-settings").len(), 1);
}

/// The next thing set starts from its top, and the panel names the one it is
/// about: its cross sends what it was given.
#[gpui::test]
fn the_panel_serves_anything(cx: &mut TestAppContext) {
    let mut rig = shown(cx, |_| div().child("a role"));
    all_within(rig.1, &["close-settings"]);
    assert_eq!(
        click(&mut rig, "close-settings"),
        [Intent::Admin(AdminIntent::Close)]
    );
    let said = walk(&mut rig);
    assert_eq!(said.last(), Some(&Intent::Admin(AdminIntent::Close)));
}

//! Rows of the "Canaux" tab dragged and pushed for real, in a window that is
//! never on screen (F581). Where each drop goes is tested in `client-core`.

use std::time::{Duration, Instant};

use disvoice_client_core::app::{
    AdminCategoryView, AdminGroupView, AdminTarget, Arrow, CategoryId, ChannelId, ChannelKindView,
    Intent,
};
use gpui::{
    Entity, Modifiers, MouseButton, Pixels, Point, ScrollDelta, ScrollWheelEvent, TestAppContext,
    VisualTestContext, point, px,
};
use tokio::sync::mpsc::UnboundedReceiver;

use super::*;
use crate::views::tests::admin_channels::{Page, channel, delete, name, page, view};

const LEFT: MouseButton = MouseButton::Left;

fn category(id: u64) -> AdminTarget {
    AdminTarget::Category(CategoryId::new(id).unwrap())
}

fn row(id: u64) -> AdminTarget {
    AdminTarget::Channel(ChannelId::new(id).unwrap())
}

fn group(id: u64, channels: std::ops::Range<u64>) -> AdminGroupView {
    let category = AdminCategoryView {
        id: CategoryId::new(id).unwrap(),
        name: name(),
        gear: None,
        delete: delete(),
    };
    let channels = channels.map(|id| channel(id, ChannelKindView::Text, false));
    AdminGroupView {
        category: Some(category),
        channels: channels.collect(),
    }
}

/// Channel 9 outside any category, 1 and 2 in the first one, the second one
/// empty.
fn groups() -> Vec<AdminGroupView> {
    let loose = AdminGroupView {
        category: None,
        ..group(1, 9..10)
    };
    vec![loose, group(1, 1..3), group(2, 0..0)]
}

struct Rig<'a> {
    cx: &'a mut VisualTestContext,
    sent: UnboundedReceiver<Intent>,
    page: Entity<Page>,
}

impl<'a> Rig<'a> {
    fn new(cx: &'a mut TestAppContext, groups: Vec<AdminGroupView>) -> Self {
        let shown = AdminChannelsView {
            groups,
            ..view(false)
        };
        let (sent, cx) = page(cx, 1_440., shown);
        let page = cx.update(|window, _| window.root::<Page>().flatten());
        let page = page.expect("the page");
        Self { cx, sent, page }
    }

    fn change(&mut self, groups: Vec<AdminGroupView>) {
        self.page.update(self.cx, |page, cx| {
            page.view.groups = groups;
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    fn moves(&self) -> ListMoves {
        self.page
            .read_with(self.cx, |page, _| page.list_moves.clone())
    }

    fn at(&mut self, selector: String) -> Point<Pixels> {
        let selector: &'static str = selector.leak();
        self.cx.debug_bounds(selector).expect(selector).center()
    }

    /// The middle of the handle of a row.
    fn handle(&mut self, target: AdminTarget) -> Point<Pixels> {
        self.at(format!("handle-{target:?}"))
    }

    fn point_at(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_move(at, LEFT, Modifiers::none());
        self.cx.run_until_parked();
    }

    /// Takes a row by its handle.
    fn lift(&mut self, target: AdminTarget) {
        let from = self.handle(target);
        self.cx.simulate_mouse_down(from, LEFT, Modifiers::none());
        self.point_at(from + point(px(0.), px(6.)));
        assert!(self.dragging(), "{target:?}");
        assert_eq!(self.sent(), [act(AdminChannelIntent::Lift)]);
    }

    fn dragging(&mut self) -> bool {
        self.cx.update(|_, cx| cx.has_active_drag())
    }

    fn let_go(&mut self, at: Point<Pixels>) -> Vec<Intent> {
        self.point_at(at);
        self.cx.simulate_mouse_up(at, LEFT, Modifiers::none());
        assert!(!self.dragging());
        self.sent()
    }

    /// What was sent, but for the trashes given up by a press elsewhere.
    fn sent(&mut self) -> Vec<Intent> {
        let sent = std::iter::from_fn(|| self.sent.try_recv().ok());
        sent.filter(|intent| !matches!(intent, Intent::Gesture(_)))
            .collect()
    }

    fn offset(&self) -> Pixels {
        self.moves().0.scroll.list().offset().y
    }
}

fn dropped(moved: AdminTarget, spot: PlaceSpot) -> Vec<Intent> {
    vec![act(AdminChannelIntent::Drop(moved, spot))]
}

fn down(by: f32) -> Point<Pixels> {
    point(px(0.), px(by))
}

/// F581: a channel goes on the side of the row where the pointer is, a
/// category and an empty one included, and at each end of the list.
#[gpui::test]
fn a_channel_is_dropped_where_the_pointer_is(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, groups());
    let moved = row(1);
    for target in [row(9), row(2), category(1), category(2)] {
        let middle = rig.handle(target);
        // A category has more room over its handle than under it.
        for (by, spot) in [
            (-9., PlaceSpot::Before(target)),
            (7., PlaceSpot::After(target)),
        ] {
            rig.lift(moved);
            let sent = rig.let_go(middle + down(by));
            assert_eq!(sent, dropped(moved, spot), "{target:?} {by}");
        }
    }
    let creation = rig.at("creation".into());
    let end = rig.at("new-category".into());
    // Even far under it, down to the bottom of the page.
    for (at, spot) in [
        (creation, PlaceSpot::First),
        (end, PlaceSpot::Last),
        (point(end.x, px(560.)), PlaceSpot::Last),
    ] {
        rig.lift(moved);
        assert_eq!(rig.let_go(at), dropped(moved, spot), "{at:?}");
    }
}

/// F581: between two groups there is always a place, and beside the list there
/// is none.
#[gpui::test]
fn there_is_no_hole_in_the_list(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, groups());
    let (top, bottom) = (
        rig.at("creation".into()),
        rig.at("new-category".into()).y + px(40.),
    );
    for moved in [row(1), category(1)] {
        let mut y = top.y;
        while y < bottom {
            rig.lift(moved);
            let sent = rig.let_go(point(top.x, y));
            assert_eq!(sent.len(), 1, "{moved:?} {y:?}");
            y += px(5.);
        }
        rig.lift(moved);
        assert_eq!(rig.let_go(point(px(5.), top.y)), []);
    }
}

/// F581: a category goes over or under another one with its channels.
#[gpui::test]
fn a_category_is_dropped_around_a_whole_group(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, groups());
    let moved = category(2);
    let (first, last, loose) = (
        rig.handle(category(1)),
        rig.handle(row(2)),
        rig.handle(row(9)),
    );
    for (at, spot) in [
        (first, PlaceSpot::Before(category(1))),
        (last, PlaceSpot::After(category(1))),
        (loose, PlaceSpot::First),
    ] {
        rig.lift(moved);
        assert_eq!(rig.let_go(at), dropped(moved, spot));
    }
}

/// F578, F581: Escape gives up the drag: nothing moves once the button is up,
/// and the next Escape is for something else.
#[gpui::test]
fn escape_gives_up_the_drag(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, groups());
    let onto = rig.handle(row(9));
    rig.lift(row(2));
    rig.point_at(onto);
    let moves = rig.moves();
    let give_up = |rig: &mut Rig| rig.cx.update(|window, cx| moves.give_up(window, cx));
    assert!(give_up(&mut rig));
    assert!(!give_up(&mut rig));
    assert_eq!(rig.let_go(onto), []);
    let keys = include_str!("../../root/keyboard.rs");
    let escape = crate::views::tests::section(keys, "_: &Cancel", "Intent::Cancel");
    assert!(escape.contains("if root.list_moves.give_up(window, cx) {"));
}

/// F581: another admin deletes the row held, or changes the list: the gesture
/// goes on, and names what is under the pointer then.
#[gpui::test]
fn the_list_changes_during_the_drag(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, groups());
    let at = rig.handle(row(9)) + down(7.);
    rig.lift(row(1));
    rig.point_at(at);
    let mut changed = groups();
    changed[0].channels = vec![channel(8, ChannelKindView::Voice, false)];
    changed[1].channels.remove(0);
    rig.change(changed);
    let sent = rig.let_go(at);
    assert_eq!(sent, dropped(row(1), PlaceSpot::After(row(8))));
}

/// F581, F572: Tab reaches the handle, ↑ and ↓ move its row, other keys do
/// not; the handle keeps the keyboard when its row changes category.
#[gpui::test]
fn the_arrows_move_the_row_of_the_handle(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, groups());
    let push = |arrow| act(AdminChannelIntent::Push(row(9), arrow));
    // The handle of the first row is the first one that answers to an arrow.
    let reached = (0..12).any(|_| {
        rig.cx.update(|window, _| window.focus_next());
        rig.cx.run_until_parked();
        rig.cx.simulate_keystrokes("up");
        rig.sent() == [push(Arrow::Up)]
    });
    assert!(reached, "by Tab");
    rig.cx.simulate_keystrokes("down shift-down left enter");
    assert_eq!(rig.sent(), [push(Arrow::Down)]);
    let mut moved = groups();
    let first = moved.remove(0).channels;
    moved[0].channels.splice(0..0, first);
    rig.change(moved);
    rig.cx.simulate_keystrokes("down");
    assert_eq!(rig.sent(), [push(Arrow::Down)]);
}

/// F581: near an end of a long list, a row held makes it scroll, by itself and
/// until it is let go; an arrow keeps its row in sight.
#[gpui::test]
fn a_long_list_scrolls(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, vec![group(1, 1..40)]);
    let scroll = rig.moves().0.scroll.clone();
    let start = Instant::now();
    let frame = |rig: &mut Rig, millis| {
        let now = start + Duration::from_millis(millis);
        let goes_on = rig.cx.update(|_, cx| scroll.frame(now, cx));
        rig.change(vec![group(1, 1..40)]);
        goes_on
    };
    let from = rig.handle(row(3));
    rig.lift(row(3));
    assert!(!frame(&mut rig, 0), "away from the ends");
    rig.point_at(point(from.x, px(590.)));
    assert!(frame(&mut rig, 1_000) && frame(&mut rig, 1_050));
    assert!(rig.offset() < px(0.), "{:?}", rig.offset());
    rig.cx.update(|window, cx| cx.stop_active_drag(window));
    assert!(!frame(&mut rig, 1_100), "let go");

    let list = scroll.list().clone();
    list.set_offset(Point::default());
    let moved_to = |id: u64| {
        let mut shown = group(1, 1..40);
        let moved = shown.channels.remove(0);
        shown.channels.insert(id as usize - 1, moved);
        vec![shown]
    };
    rig.change(moved_to(1));
    assert_eq!(rig.offset(), px(0.));
    let from = (row(1), (CategoryId::new(1).ok(), 0));
    rig.moves().0.pushed.set(Some(from));
    rig.change(moved_to(39));
    let shown = rig.handle(row(1));
    assert!(
        list.bounds().contains(&shown),
        "{shown:?} {:?}",
        list.bounds()
    );
}

/// F581: the only channel outside any category is followed to the first one,
/// at the same rank; after a turn of the wheel, a row calls the list back no
/// more.
#[gpui::test]
fn the_wheel_leaves_the_row_moved(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, vec![group(1, 1..40)]);
    let moves = rig.moves();
    let from = (row(90), (None, 0));
    moves.0.pushed.set(Some(from));
    assert!(!moves.arrived(row(90), (None, 0)));
    assert!(moves.arrived(row(90), (CategoryId::new(1).ok(), 0)));
    assert!(!moves.arrived(row(90), (None, 0)), "said once");
    moves.0.pushed.set(Some(from));
    let at = rig.handle(row(3));
    rig.cx.simulate_event(ScrollWheelEvent {
        position: at,
        delta: ScrollDelta::Pixels(down(-30.)),
        ..ScrollWheelEvent::default()
    });
    assert!(rig.offset() < px(0.), "it scrolled");
    assert_eq!(moves.0.pushed.get(), None);
}

/// The list starts from its top each time the tab is shown.
#[gpui::test]
fn the_list_goes_back_to_its_top(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, vec![group(1, 1..40)]);
    let elsewhere = AppView::for_interface_tests().expect("a theme");
    assert!(rig.moves().0.scroll.by(px(50.)));
    rig.moves().follow(&elsewhere);
    assert_eq!(rig.offset(), px(0.));
}

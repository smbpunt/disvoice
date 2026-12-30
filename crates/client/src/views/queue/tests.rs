//! The rows of a queue, really laid out and drawn by GPUI in a window that is
//! never on screen (F567). Its text system gives each character the same width:
//! the letters are not those of the client, the layout is. Its clock only moves
//! when told to.

use std::time::Duration;

use disvoice_client_core::app::{
    ChannelId, Intent, PlaybackEntryId, PlayingKind, PlayingView, QueueButtonsView, QueueId,
    QueueItemView, QueueView,
};
use disvoice_client_core::desktop::MotionPreference;
use disvoice_theme::BuiltIn;
use gpui::{
    Bounds, Context, Entity, InteractiveElement as _, IntoElement, KeyUpEvent, Keystroke,
    Modifiers, MouseButton, MouseExitEvent, ParentElement as _, Pixels, Point, Render, ScrollDelta,
    ScrollWheelEvent, Styled as _, TestAppContext, VisualTestContext, Window, div, point, px,
};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use super::{QueueScroll, rows};
use crate::intents::Intents;
use crate::theme;

/// Longest title that the server gives, in characters (`PreviewTitle`).
const LONGEST: usize = 150;
/// Room of the list in the right column, and a narrower one.
const WIDTHS: [Pixels; 2] = [px(216.), px(120.)];
/// A place of the window outside the list.
const AWAY: Point<Pixels> = point(px(400.), px(400.));
/// Names of the bounds of the first rows and of their buttons.
const ROWS: [&str; 2] = ["queue-item-1", "queue-item-2"];
const BUTTONS: [&str; 2] = ["queue-remove-1", "queue-remove-2"];

/// The list alone, and how many times it was drawn.
struct Shown {
    queue: QueueView,
    width: Pixels,
    scroll: QueueScroll,
    intents: Intents,
    draws: usize,
}

impl Render for Shown {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.draws += 1;
        let t = theme::current(cx);
        let list = div().flex().size_full().child(
            div()
                .flex()
                .flex_col()
                .debug_selector(|| "list".into())
                .w(self.width)
                .h(px(200.))
                .text_size(t.text.md)
                .child(rows(&self.queue, &self.scroll, (&self.intents, &t))),
        );
        self.scroll.pointer().around(list)
    }
}

fn long() -> String {
    "W".repeat(LONGEST)
}

fn item(number: usize, title: &str) -> QueueItemView {
    let entry = PlaybackEntryId::new(number as u64).unwrap();
    QueueItemView {
        entry,
        number,
        playing: PlayingView {
            kind: PlayingKind::Music,
            label: "Music".into(),
            title: title.into(),
        },
        details: format!("Requested by {}", "Alice".repeat(6)),
        remove: Some(("Remove".into(), id().dropped(entry, entry))),
    }
}

fn id() -> QueueId {
    QueueId::for_interface_tests(ChannelId::new(1).unwrap())
}

fn queue(titles: &[&str], motion: MotionPreference) -> QueueView {
    let items = titles.iter().zip(1..);
    QueueView {
        id: id(),
        title: String::new(),
        channel: String::new(),
        close: id().dropped(
            PlaybackEntryId::new(1).unwrap(),
            PlaybackEntryId::new(1).unwrap(),
        ),
        banner: None,
        music: None,
        buttons: QueueButtonsView {
            next: None,
            clear: None,
            clear_mine: None,
            stop: None,
        },
        items: items.map(|(title, number)| item(number, title)).collect(),
        movable: true,
        note: None,
        motion,
    }
}

struct Rig<'a> {
    cx: &'a mut VisualTestContext,
    view: Entity<Shown>,
    sent: UnboundedReceiver<Intent>,
}

impl<'a> Rig<'a> {
    /// An active window that shows these titles, the pointer elsewhere.
    fn new(cx: &'a mut TestAppContext, titles: &[&str], motion: MotionPreference) -> Self {
        cx.update(|cx| theme::install(BuiltIn::Dark.theme().unwrap().into(), cx));
        let (sender, sent) = unbounded_channel();
        let queue = queue(titles, motion);
        let (view, cx) = cx.add_window_view(|_, _| Shown {
            queue,
            width: WIDTHS[0],
            scroll: QueueScroll::default(),
            intents: Intents::new(sender),
            draws: 0,
        });
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        let mut rig = Self { cx, view, sent };
        rig.point_at(AWAY, None);
        rig
    }

    fn change(&mut self, change: impl FnOnce(&mut Shown)) {
        self.view.update(self.cx, |shown, cx| {
            change(shown);
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    fn bounds(&mut self, name: &'static str) -> Bounds<Pixels> {
        self.cx.debug_bounds(name).expect(name)
    }

    fn point_at(&mut self, at: Point<Pixels>, held: Option<MouseButton>) {
        self.cx.simulate_mouse_move(at, held, Modifiers::none());
    }

    /// The pointer on the number of a row, away from its title.
    fn point_at_row(&mut self, name: &'static str) {
        let row = self.bounds(name);
        self.point_at(row.origin + point(px(3.), px(5.)), None);
    }

    fn drawn(&self) -> usize {
        self.view.read_with(self.cx, |shown, _| shown.draws)
    }

    /// Draws while this time goes by, ten milliseconds at a time.
    fn draws_in(&mut self, time: Duration) -> usize {
        let before = self.drawn();
        let tick = Duration::from_millis(10);
        for _ in 0..time.as_millis() / tick.as_millis() {
            self.cx.executor().advance_clock(tick);
            self.cx.run_until_parked();
        }
        self.drawn() - before
    }

    /// A long title pointed at, until it slides.
    fn slide(&mut self, name: &'static str) {
        self.point_at_row(name);
        assert_eq!(self.draws_in(ms(980)), 0, "it waits");
        assert!(self.draws_in(ms(500)) > 10, "it slides");
    }
}

fn ms(time: u64) -> Duration {
    Duration::from_millis(time)
}

/// F567: a short title and the longest one: the row is as wide as the list, the
/// whole button at its right edge.
#[gpui::test]
fn the_button_is_at_the_right_edge(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, &["Hi", &long()], MotionPreference::Full);
    for width in WIDTHS {
        rig.change(|shown| shown.width = width);
        let list = rig.bounds("list");
        assert_eq!(list.size.width, width);
        let margin = rig.cx.update(|_, cx| theme::current(cx).space.md);
        for (row, button) in ROWS.into_iter().zip(BUTTONS) {
            let (row, button) = (rig.bounds(row), rig.bounds(button));
            assert_eq!((row.left(), row.right()), (list.left(), list.right()));
            assert_eq!(button.right(), row.right() - margin);
            assert!(button.size.width > px(14.), "{button:?}");
            assert!(button.top() >= row.top() && button.bottom() <= row.bottom());
        }
    }
}

/// F567: Tab goes from button to button, Enter takes the item out; so does a
/// click, and nothing else is sent.
#[gpui::test]
fn the_button_takes_the_keyboard_and_the_click(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, &["Hi", &long()], MotionPreference::Full);
    let remove = |number| item(number, "").remove.unwrap().1;
    for number in 1..=2 {
        rig.cx.update(|window, _| window.focus_next());
        rig.cx.run_until_parked();
        rig.cx.simulate_keystrokes("enter");
        let keystroke = Keystroke::parse("enter").unwrap();
        rig.cx.simulate_event(KeyUpEvent { keystroke });
        assert_eq!(rig.sent.try_recv().ok(), Some(remove(number)));
    }
    let at = rig.bounds(BUTTONS[1]).center();
    rig.cx.simulate_click(at, Modifiers::none());
    assert_eq!(rig.sent.try_recv().ok(), Some(remove(2)));
    assert!(rig.sent.try_recv().is_err());
}

/// F567: a title that fits draws nothing again, pointed at or not; nor does a
/// long one without the pointer.
#[gpui::test]
fn nothing_is_drawn_again_when_nothing_slides(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, &["Hi", &long()], MotionPreference::Full);
    assert_eq!(rig.draws_in(ms(5000)), 0);
    // GPUI draws once for the cursor of a row that can be dragged.
    rig.change(|shown| shown.queue.movable = false);
    let before = rig.drawn();
    rig.point_at_row(ROWS[0]);
    assert_eq!(rig.draws_in(ms(5000)), 0);
    assert_eq!(rig.drawn(), before, "the pointer itself draws nothing");
}

/// The pointer leaves and comes back while nothing waits: it is known where it
/// is when a long title comes.
#[gpui::test]
fn the_pointer_is_followed_over_an_empty_queue(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, &[&long()], MotionPreference::Full);
    let row = rig.bounds(ROWS[0]).center();
    let waiting = |rig: &mut Rig, titles: &[&str]| {
        let queue = queue(titles, MotionPreference::Full);
        rig.change(|shown| shown.queue = queue);
    };
    waiting(&mut rig, &[]);
    rig.point_at(row, None);
    rig.cx.simulate_event(MouseExitEvent::default());
    waiting(&mut rig, &[&long()]);
    assert_eq!(rig.draws_in(ms(5000)), 0, "it left");
    waiting(&mut rig, &[]);
    rig.point_at(row, None);
    waiting(&mut rig, &[&long()]);
    assert!(rig.draws_in(ms(1500)) > 10, "it is back");
}

/// F567: a long title slides while its row is pointed at, at thirty draws a
/// second at most, and stops as soon as the pointer leaves the row.
#[gpui::test]
fn a_long_title_slides_under_the_pointer(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, &["Hi", &long()], MotionPreference::Full);
    for movable in [true, false] {
        rig.change(|shown| shown.queue.movable = movable);
        rig.slide(ROWS[1]);
        let draws = rig.draws_in(ms(1000));
        assert!((20..=30).contains(&draws), "{draws} draws in a second");
        rig.point_at_row(ROWS[0]);
        assert_eq!(rig.draws_in(ms(5000)), 0);
    }
}

/// The pointer leaves the window by the edge the list is against: GPUI keeps its
/// last place, the title stops all the same, and slides when it comes back.
#[gpui::test]
fn a_title_stops_when_the_pointer_leaves_the_window(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, &[&long()], MotionPreference::Full);
    rig.slide(ROWS[0]);
    rig.cx.simulate_event(MouseExitEvent::default());
    assert_eq!(rig.draws_in(ms(5000)), 0);
    rig.slide(ROWS[0]);
    rig.cx.deactivate_window();
    assert_eq!(rig.draws_in(ms(5000)), 0, "another window is in front");
}

/// F562, F567: nothing slides while a row is dragged; let go on another, it
/// sends the move as before.
#[gpui::test]
fn nothing_slides_while_a_row_is_dragged(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, &[&long(), &long()], MotionPreference::Full);
    rig.slide(ROWS[0]);
    let from = rig.bounds(ROWS[0]).center();
    let onto = rig.bounds(ROWS[1]).center();
    let left = MouseButton::Left;
    rig.cx.simulate_mouse_down(from, left, Modifiers::none());
    rig.point_at(from + point(px(0.), px(8.)), Some(left));
    rig.point_at(onto, Some(left));
    assert!(rig.cx.update(|_, cx| cx.has_active_drag()));
    assert_eq!(rig.draws_in(ms(5000)), 0);
    rig.cx.simulate_mouse_up(onto, left, Modifiers::none());
    let entry = |number| PlaybackEntryId::new(number).unwrap();
    assert_eq!(
        rig.sent.try_recv().ok(),
        Some(id().dropped(entry(1), entry(2)))
    );
    assert_eq!(rig.draws_in(ms(980)), 0, "it waits again");
    assert!(rig.draws_in(ms(500)) > 10, "under the pointer once let go");
}

/// F567: the system asks for fewer animations while a title slides.
#[gpui::test]
fn fewer_animations_stop_the_title(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, &[&long()], MotionPreference::Full);
    rig.slide(ROWS[0]);
    rig.change(|shown| shown.queue.motion = MotionPreference::Reduced);
    assert_eq!(rig.draws_in(ms(5000)), 0);
}

/// X155: with fewer animations, a title that is cut opens a tooltip, one that
/// fits does not; otherwise, no row does.
#[gpui::test]
fn only_a_cut_title_that_cannot_slide_has_a_tooltip(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, &["Hi", &long()], MotionPreference::Reduced);
    for (motion, row, shown) in [
        // GPUI never forgets the bounds of what was drawn once: it is last.
        (MotionPreference::Full, ROWS[1], false),
        (MotionPreference::Reduced, ROWS[0], false),
        (MotionPreference::Reduced, ROWS[1], true),
    ] {
        rig.change(|shown| shown.queue.motion = motion);
        rig.point_at(AWAY, None);
        rig.draws_in(ms(1000));
        rig.point_at_row(row);
        rig.draws_in(ms(1000));
        let tip = rig.cx.debug_bounds("tooltip");
        assert_eq!(tip.is_some(), shown, "{motion:?} {row}");
    }
}

/// F567: the item pointed at goes away: the one that takes its place starts from
/// its own start, and nothing is drawn for the one that left.
#[gpui::test]
fn the_next_item_starts_from_its_start(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, &[&long(), &long()], MotionPreference::Full);
    rig.slide(ROWS[0]);
    rig.change(|shown| shown.queue.items = [item(2, &long())].into());
    assert_eq!(rig.draws_in(ms(980)), 0, "it waits");
    assert!(rig.draws_in(ms(500)) > 10, "it slides");
    rig.change(|shown| shown.queue.items = [item(3, "Hi")].into());
    assert_eq!(rig.draws_in(ms(5000)), 0);
}

/// F567: the wheel brings a long title under a pointer that does not move.
#[gpui::test]
fn the_wheel_changes_the_row_under_a_still_pointer(cx: &mut TestAppContext) {
    let long = long();
    let mut titles = ["Hi"; 40];
    titles[1] = &long;
    let mut rig = Rig::new(cx, &titles, MotionPreference::Full);
    rig.point_at_row(ROWS[0]);
    let row = rig.bounds(ROWS[0]);
    rig.cx.simulate_event(ScrollWheelEvent {
        position: row.origin + point(px(3.), px(5.)),
        delta: ScrollDelta::Pixels(point(px(0.), -row.size.height)),
        ..ScrollWheelEvent::default()
    });
    assert_eq!(rig.draws_in(ms(980)), 0, "it waits");
    assert!(rig.draws_in(ms(500)) > 10, "it slides");
}

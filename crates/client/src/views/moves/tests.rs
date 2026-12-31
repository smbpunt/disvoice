//! A list whose rows only have a number, as the roles will: the gestures of
//! every list, really made in a window that is never on screen.

use disvoice_client_core::app::{AdminIntent, SelectId};
use disvoice_theme::BuiltIn;
use gpui::{Entity, Modifiers, MouseButton, Point, TestAppContext, VisualTestContext, px, size};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use super::*;

/// A row of the list, by its name.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Row(char);

/// Over this row, or under it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Spot {
    Over(Row),
    Under(Row),
}

fn said(what: String) -> Intent {
    Intent::Admin(AdminIntent::Fold(SelectId::new(what)))
}

struct List {
    rows: Vec<Row>,
    moves: Moves<Row, usize>,
    intents: Intents,
}

impl Render for List {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        let pen = Pen {
            theme: &t,
            intents: &self.intents,
        };
        let zones = Zones {
            held: self.moves.held(cx),
            moves: Box::new(
                |held, spot| !matches!(spot, Spot::Over(row) | Spot::Under(row) if row == held),
            ),
            drop: |held, spot| said(format!("{held:?} {spot:?}")),
            pen,
        };
        let rows = self.rows.iter().enumerate().map(|(rank, row)| {
            let row = *row;
            let handle = handle(
                &self.moves,
                Handle {
                    row: Dragged {
                        entry: row,
                        name: "a name far too long for the narrowest window".into(),
                    },
                    rank,
                    hint: "Move",
                    lift: said("lift".into()),
                    push: move |arrow| said(format!("{row:?} {arrow:?}")),
                },
                pen,
            );
            let line = div().w_full().child(handle);
            let line = zones.halves(line, Pixels::ZERO, [Spot::Over(row), Spot::Under(row)]);
            self.moves.in_sight(line, row, rank)
        });
        let body = div()
            .id("list")
            .flex()
            .flex_col()
            .size_full()
            .overflow_y_scroll();
        self.moves.scrolls(body).children(rows)
    }
}

struct Rig<'a> {
    cx: &'a mut VisualTestContext,
    list: Entity<List>,
    sent: UnboundedReceiver<Intent>,
}

impl<'a> Rig<'a> {
    fn new(cx: &'a mut TestAppContext, names: &str) -> Self {
        cx.update(|cx| theme::install(BuiltIn::Dark.theme().unwrap().into(), cx));
        let (sender, sent) = unbounded_channel();
        let (list, cx) = cx.add_window_view(|_, _| List {
            rows: names.chars().map(Row).collect(),
            moves: Moves::default(),
            intents: Intents::new(sender),
        });
        cx.simulate_resize(size(px(860.), px(200.)));
        cx.run_until_parked();
        Self { cx, list, sent }
    }

    fn handle(&mut self, row: char) -> Point<Pixels> {
        let name: &'static str = format!("handle-{:?}", Row(row)).leak();
        self.cx.debug_bounds(name).expect(name).center()
    }

    fn sent(&mut self) -> Vec<Intent> {
        std::iter::from_fn(|| self.sent.try_recv().ok()).collect()
    }

    fn lift(&mut self, row: char) {
        let from = self.handle(row);
        let left = MouseButton::Left;
        self.cx.simulate_mouse_down(from, left, Modifiers::none());
        self.point_at(from + point(px(0.), px(6.)));
        assert_eq!(self.sent(), [said("lift".into())]);
    }

    fn point_at(&mut self, at: Point<Pixels>) {
        let left = MouseButton::Left;
        self.cx.simulate_mouse_move(at, left, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn let_go(&mut self, at: Point<Pixels>) -> Vec<Intent> {
        self.point_at(at);
        let left = MouseButton::Left;
        self.cx.simulate_mouse_up(at, left, Modifiers::none());
        self.sent()
    }
}

/// F615: let go on either half of a row, the one held goes on that side.
#[gpui::test]
fn a_row_is_dropped_on_the_side_of_another(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, "abc");
    let onto = rig.handle('c');
    for (by, side) in [(-6., "Over"), (6., "Under")] {
        rig.lift('a');
        let sent = rig.let_go(onto + point(px(0.), px(by)));
        assert_eq!(sent, [said(format!("Row('a') {side}(Row('c'))"))]);
    }
}

/// F578: Escape gives the drag up, once: the next one is for something else.
#[gpui::test]
fn escape_gives_the_drag_up(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, "abc");
    let moves = rig.list.read_with(rig.cx, |list, _| list.moves.clone());
    let onto = rig.handle('c');
    rig.lift('a');
    rig.point_at(onto);
    let give_up = |rig: &mut Rig| rig.cx.update(|window, cx| moves.give_up(window, cx));
    assert!(give_up(&mut rig));
    assert!(!give_up(&mut rig));
    assert_eq!(rig.let_go(onto), []);
}

/// F615: Tab reaches each handle, ↑ and ↓ move its row, which stays in sight.
#[gpui::test]
fn the_arrows_move_a_row_and_keep_it_in_sight(cx: &mut TestAppContext) {
    let names = "abcdefghijklmnopqrstuvwxyz";
    let mut rig = Rig::new(cx, names);
    for row in ['a', 'b'] {
        rig.cx.update(|window, _| window.focus_next());
        rig.cx.run_until_parked();
        rig.cx.simulate_keystrokes("up down shift-down left");
        let pushed = ["Up", "Down"].map(|arrow| said(format!("{:?} {arrow}", Row(row))));
        assert_eq!(rig.sent(), pushed);
    }
    // `b` goes to the end of a list higher than the window.
    rig.list.update(rig.cx, |list, cx| {
        let moved = list.rows.remove(1);
        list.rows.push(moved);
        cx.notify();
    });
    rig.cx.run_until_parked();
    let shown = rig.handle('b');
    assert!(shown.y > px(0.) && shown.y < px(200.), "{shown:?}");
    // The handle stays whole in the narrowest window (F576).
    assert!(shown.x > px(0.) && shown.x < px(860.));
}

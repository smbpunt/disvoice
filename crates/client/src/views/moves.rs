//! Rows of a list put in order by hand (F562, F581): dragged, with a line where
//! they would go, or moved by the arrows of the keyboard. One logic for every
//! list, whatever its rows are: `K` names a row, `R` says where it stands. Rows
//! are named, never by their ranks: the list may change meanwhile. Where a row
//! goes is decided by `client-core`.
//!
//! A list keeps a [`Moves`], gives each row its [`handle`] and says where the
//! row held may go with [`Zones`]. The queue, whose whole rows are taken and
//! receive, only uses [`dragged_by`] and [`receives`].

#[cfg(test)]
mod tests;

use std::cell::Cell;
use std::fmt::Debug;
use std::rc::Rc;

use disvoice_client_core::app::{Arrow, Intent};
use gpui::{
    App, AppContext as _, Bounds, Context, Div, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement as _, Pixels, Render, SharedString, Stateful, StatefulInteractiveElement,
    StyleRefinement, Styled as _, Window, canvas, div, point,
};

use super::Pen;
use super::controls::{by_tab, tool_button};
use super::widgets::{EdgeScroll, card_surface, one_line};
use crate::icons;
use crate::intents::Intents;
use crate::theme;

/// Row being dragged, and what is drawn under the pointer: its name.
#[derive(Clone)]
pub(super) struct Dragged<K> {
    pub(super) entry: K,
    pub(super) name: SharedString,
}

impl<K: 'static> Render for Dragged<K> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        card_surface(&t)
            .max_w(t.size.members_column)
            .px(t.space.md)
            .py(t.space.sm)
            .rounded(t.radius.md)
            .font_family(t.font.ui)
            .text_size(t.text.sm)
            .text_color(t.color.text)
            .child(one_line(self.name.clone()))
    }
}

/// `element` takes `row` away when it is dragged; `lifted` is told so.
pub(super) fn dragged_by<K: Clone + 'static>(
    element: Stateful<Div>,
    row: Dragged<K>,
    lifted: impl Fn(&K) + 'static,
) -> Stateful<Div> {
    element.cursor_grab().on_drag(row, move |row, _, _, cx| {
        lifted(&row.entry);
        cx.new(|_| row.clone())
    })
}

/// `element` receives a row: `lit` draws it with that row over it, `dropped`
/// says what letting it go there sends.
pub(super) fn receives<K: 'static, E: InteractiveElement>(
    element: E,
    lit: impl Fn(StyleRefinement, &Dragged<K>) -> StyleRefinement + 'static,
    dropped: impl Fn(&Dragged<K>) -> Intent + 'static,
    intents: &Intents,
) -> E {
    let intents = intents.clone();
    element
        .drag_over::<Dragged<K>>(move |style, row, _, _| lit(style, row))
        .on_drop(move |row: &Dragged<K>, _, _| intents.send(dropped(row)))
}

/// Moves of a list, kept between two draws.
pub(crate) struct Moves<K, R>(pub(super) Rc<State<K, R>>);

pub(super) struct State<K, R> {
    pub(super) scroll: EdgeScroll,
    /// The row being dragged.
    held: Cell<Option<K>>,
    /// The row an arrow moves, and where it was: it stays in sight.
    pub(super) pushed: Cell<Option<(K, R)>>,
}

impl<K, R> Clone for Moves<K, R> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<K, R> Default for Moves<K, R> {
    fn default() -> Self {
        Self(Rc::new(State {
            scroll: EdgeScroll::default(),
            held: Cell::new(None),
            pushed: Cell::new(None),
        }))
    }
}

impl<K: Copy + PartialEq + 'static, R: Copy + PartialEq + 'static> Moves<K, R> {
    /// The list is no longer shown: it will start from its top.
    pub(super) fn left(&self) {
        let top = point(Pixels::ZERO, Pixels::ZERO);
        self.0.scroll.list().set_offset(top);
        self.0.pushed.set(None);
    }

    /// Escape during a drag: the row stays where it is. `false`: none was
    /// dragged.
    pub(crate) fn give_up(&self, window: &mut Window, cx: &mut App) -> bool {
        self.held(cx).is_some() && cx.stop_active_drag(window)
    }

    /// The row being dragged.
    pub(super) fn held(&self, cx: &App) -> Option<K> {
        if !cx.has_active_drag() {
            self.0.held.set(None);
        }
        self.0.held.get()
    }

    /// `body`, which scrolls the list, also does when a row is held near its
    /// ends.
    pub(super) fn scrolls(&self, body: Stateful<Div>) -> Stateful<Div> {
        let (scroll, wheel) = (self.0.scroll.clone(), self.clone());
        body.track_scroll(self.0.scroll.list())
            // Looking elsewhere: the row an arrow moved no longer calls back.
            .on_scroll_wheel(move |_, _, _| wheel.0.pushed.set(None))
            .on_drag_move::<Dragged<K>>(move |event, window, cx| {
                scroll.follow(event.event.position.y, window, cx);
            })
    }

    /// Has the arrow just taken this row there? Said once.
    pub(super) fn arrived(&self, row: K, rank: R) -> bool {
        let pushed = self.0.pushed.get();
        let arrived = pushed.is_some_and(|(moved, from)| moved == row && from != rank);
        if arrived {
            self.0.pushed.set(None);
        }
        arrived
    }

    /// `element`, that of `row`, which stays in sight when an arrow moves it.
    pub(super) fn in_sight(&self, element: Div, row: K, rank: R) -> Div {
        if !self.arrived(row, rank) {
            return element;
        }
        let moves = self.clone();
        let place = canvas(
            move |bounds, window, cx| moves.keep_in_sight(bounds, window, cx),
            |_, (), _, _| {},
        );
        element.relative().child(place.absolute().inset_0())
    }

    /// A row moved by an arrow: scrolled to if it went out of sight.
    fn keep_in_sight(&self, row: Bounds<Pixels>, window: &Window, cx: &mut App) {
        let list = self.0.scroll.list().bounds();
        let step = if row.top() < list.top() {
            row.top() - list.top()
        } else if row.bottom() > list.bottom() {
            row.bottom() - list.bottom()
        } else {
            return;
        };
        if self.0.scroll.by(step) {
            window.defer(cx, |window, _| window.refresh());
        }
    }
}

/// A row and what its handle sends.
pub(super) struct Handle<K, R, P> {
    pub(super) row: Dragged<K>,
    /// Where it stands: only to see that it moved.
    pub(super) rank: R,
    /// Hint of the handle.
    pub(super) hint: &'static str,
    /// Sent when the row is taken.
    pub(super) lift: Intent,
    /// Sent by ↑ and ↓.
    pub(super) push: P,
}

/// Handle of a row: dragged, it takes the row away; ↑ and ↓ move it by one
/// place.
pub(super) fn handle<K, R, P>(
    moves: &Moves<K, R>,
    handle: Handle<K, R, P>,
    pen: Pen<'_>,
) -> Stateful<Div>
where
    K: Copy + PartialEq + Debug + 'static,
    R: Copy + PartialEq + 'static,
    P: Fn(Arrow) -> Intent + 'static,
{
    let t = pen.theme;
    let Handle {
        row,
        rank,
        hint,
        lift,
        push,
    } = handle;
    let key = row.entry;
    let id = SharedString::from(format!("handle-{key:?}"));
    let selector = id.to_string();
    let (lifted, lifts) = (moves.clone(), pen.intents.clone());
    let (moves, intents) = (moves.clone(), pen.intents.clone());
    let button = tool_button(id, icons::GRIP, hint, t)
        .debug_selector(move || selector)
        .border(t.size.border)
        .border_color(t.color.transparent);
    let button = dragged_by(button, row, move |row| {
        lifted.0.held.set(Some(*row));
        lifted.0.pushed.set(None);
        lifts.send(lift.clone());
    });
    let button = button.on_key_down(move |event: &KeyDownEvent, _, cx| {
        let arrow = match event.keystroke.key.as_str() {
            "up" => Arrow::Up,
            "down" => Arrow::Down,
            _ => return,
        };
        if event.keystroke.modifiers.modified() {
            return;
        }
        cx.stop_propagation();
        moves.0.pushed.set(Some((key, rank)));
        intents.send(push(arrow));
    });
    by_tab(button, t)
}

/// What a zone covers of the element under it.
#[derive(Clone, Copy)]
pub(super) enum Part {
    /// Its upper half, and this much over it.
    Upper(Pixels),
    Lower,
    /// All of it and this much over it, the line at the top.
    WholeFrom(Pixels),
    /// All of it and this much under it, the line at the bottom.
    WholeTo(Pixels),
}

/// The places where the row held may be let go, each named by an `S`. Nothing
/// outside a drag.
pub(super) struct Zones<'a, K, S> {
    /// The row held.
    pub(super) held: Option<K>,
    /// Would this row move, let go there?
    pub(super) moves: Box<dyn Fn(K, S) -> bool + 'a>,
    /// What letting it go there sends.
    pub(super) drop: fn(K, S) -> Intent,
    pub(super) pen: Pen<'a>,
}

impl<K: Copy + 'static, S: Copy + 'static> Zones<'_, K, S> {
    /// The row held goes `before` or `after` this element, by the half the
    /// pointer is on. `above`: room between the element and the one over it.
    pub(super) fn halves(&self, element: Div, above: Pixels, [before, after]: [S; 2]) -> Div {
        let element = self.zone(element, Part::Upper(above), before);
        self.zone(element, Part::Lower, after)
    }

    /// Lets the row go at `spot` over this part of `element`, the line shown
    /// only if it would move.
    pub(super) fn zone(&self, element: Div, part: Part, spot: S) -> Div {
        let Some(held) = self.held else {
            return element;
        };
        let t = self.pen.theme;
        let whole = || div().absolute().left_0().right_0();
        let none = Pixels::ZERO;
        let (place, above, below, line_at_top) = match part {
            Part::Upper(above) => (whole().top_0().h_1_2(), above, none, true),
            Part::Lower => (whole().bottom_0().h_1_2(), none, none, false),
            Part::WholeFrom(above) => (whole().inset_0(), above, none, true),
            Part::WholeTo(below) => (whole().inset_0(), none, below, false),
        };
        let (moves, drop) = ((self.moves)(held, spot), self.drop);
        let (thick, ink) = (t.size.border_thick, t.color.accent);
        let zone = div()
            .absolute()
            .left_0()
            .right_0()
            .top(-above)
            .bottom(-below);
        let zone = receives(
            zone,
            move |style, _: &Dragged<K>| match (moves, line_at_top) {
                (false, _) => style,
                (true, true) => style.border_t(thick).border_color(ink),
                (true, false) => style.border_b(thick).border_color(ink),
            },
            move |row| drop(row.entry, spot),
            self.pen.intents,
        );
        element.relative().child(place.child(zone))
    }
}

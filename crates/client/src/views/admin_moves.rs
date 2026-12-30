//! Rows of the "Canaux" tab moved by their handle (F581): dragged, with a line
//! where they would go, or by the arrows of the keyboard. Rows are named, never
//! by their ranks: another admin may change the list meanwhile. Where a row
//! goes is decided by `client-core` ([`AdminChannelsView::moves`]).

#[cfg(test)]
mod tests;

use std::cell::Cell;
use std::rc::Rc;

use disvoice_client_core::app::{
    AdminChannelIntent, AdminChannelsView, AdminIntent, AdminTab, AdminTarget, AppView, Arrow,
    CategoryId, Intent, ModalView, PlaceSpot,
};
use disvoice_client_core::i18n::AdminLabel;
use gpui::{
    App, AppContext as _, Bounds, Context, Div, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Pixels, Render, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window, canvas, div, point,
};

use super::Ctx;
use super::controls::{by_tab, tool_button};
use super::widgets::{EdgeScroll, card_surface, one_line};
use crate::icons;
use crate::theme;

/// Row being dragged, and what is drawn under the pointer: its name.
#[derive(Clone)]
struct DraggedPlace {
    target: AdminTarget,
    name: SharedString,
}

impl Render for DraggedPlace {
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

/// Category and rank of a row on screen: only to see that it moved.
pub(super) type Rank = (Option<CategoryId>, usize);

/// Moves of the list, kept between two draws.
#[derive(Clone, Default)]
pub(crate) struct ListMoves(Rc<State>);

#[derive(Default)]
struct State {
    scroll: EdgeScroll,
    /// The row being dragged.
    held: Cell<Option<AdminTarget>>,
    /// The row an arrow moves, and where it was: it stays in sight.
    pushed: Cell<Option<(AdminTarget, Rank)>>,
}

impl ListMoves {
    /// Before each draw of the window: away from the tab, the list goes back to
    /// its top.
    pub(crate) fn follow(&self, view: &AppView) {
        let shown =
            matches!(&view.modal, Some(ModalView::Admin(admin)) if admin.tab == AdminTab::Channels);
        if !shown {
            let top = point(Pixels::ZERO, Pixels::ZERO);
            self.0.scroll.list().set_offset(top);
            self.0.pushed.set(None);
        }
    }

    /// Escape during a drag: the row stays where it is. `false`: none was
    /// dragged.
    pub(crate) fn give_up(&self, window: &mut Window, cx: &mut App) -> bool {
        self.held(cx).is_some() && cx.stop_active_drag(window)
    }

    /// The row being dragged.
    fn held(&self, cx: &App) -> Option<AdminTarget> {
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
            .on_drag_move::<DraggedPlace>(move |event, window, cx| {
                scroll.follow(event.event.position.y, window, cx);
            })
    }

    /// Has the arrow just taken this row there? Said once.
    fn arrived(&self, target: AdminTarget, rank: Rank) -> bool {
        let pushed = self.0.pushed.get();
        let arrived = pushed.is_some_and(|(row, from)| row == target && from != rank);
        if arrived {
            self.0.pushed.set(None);
        }
        arrived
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

fn act(action: AdminChannelIntent) -> Intent {
    Intent::Admin(AdminIntent::Channels(action))
}

/// Handle of a row: dragged, it takes the row away; ↑ and ↓ move it by one
/// place.
pub(super) fn handle(target: AdminTarget, name: &str, rank: Rank, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let id = SharedString::from(format!("handle-{target:?}"));
    let selector = id.to_string();
    let dragged = DraggedPlace {
        target,
        name: SharedString::from(name.to_owned()),
    };
    let (lifted, lifts) = (ctx.list_moves.clone(), ctx.intents.clone());
    let (moves, intents) = (ctx.list_moves.clone(), ctx.intents.clone());
    let button = tool_button(id, icons::GRIP, AdminLabel::MoveHint.text(ctx.lang), t)
        .debug_selector(move || selector)
        .border(t.size.border)
        .border_color(t.color.transparent)
        .cursor_grab()
        .on_drag(dragged, move |dragged, _, _, cx| {
            lifted.0.held.set(Some(dragged.target));
            lifted.0.pushed.set(None);
            lifts.send(act(AdminChannelIntent::Lift));
            cx.new(|_| dragged.clone())
        })
        .on_key_down(move |event: &KeyDownEvent, _, cx| {
            let arrow = match event.keystroke.key.as_str() {
                "up" => Arrow::Up,
                "down" => Arrow::Down,
                _ => return,
            };
            if event.keystroke.modifiers.modified() {
                return;
            }
            cx.stop_propagation();
            moves.0.pushed.set(Some((target, rank)));
            intents.send(act(AdminChannelIntent::Push(target, arrow)));
        });
    by_tab(button, t)
}

/// `row`, which stays in sight when an arrow moves it.
pub(super) fn in_sight(row: Div, target: AdminTarget, rank: Rank, ctx: &Ctx) -> Div {
    if !ctx.list_moves.arrived(target, rank) {
        return row;
    }
    let moves = ctx.list_moves.clone();
    let place = canvas(
        move |bounds, window, cx| moves.keep_in_sight(bounds, window, cx),
        |_, (), _, _| {},
    );
    row.relative().child(place.absolute().inset_0())
}

/// What a zone covers of the row under it.
#[derive(Clone, Copy)]
enum Part {
    /// Its upper half, and this much over it.
    Upper(Pixels),
    Lower,
    /// All of it and this much over it, the line at the top.
    WholeFrom(Pixels),
    /// All of it and this much under it, the line at the bottom.
    WholeTo(Pixels),
}

/// The places where the row being dragged may be let go. Nothing outside a
/// drag.
pub(super) struct Drops<'a> {
    view: &'a AdminChannelsView,
    held: Option<AdminTarget>,
    ctx: &'a Ctx<'a>,
}

impl<'a> Drops<'a> {
    pub(super) fn new(view: &'a AdminChannelsView, ctx: &'a Ctx<'a>, cx: &App) -> Self {
        Self {
            view,
            held: ctx.list_moves.held(cx),
            ctx,
        }
    }

    /// A channel goes over or under another, or at the end of what is over a
    /// category and at its start. `above`: room between the row and the one
    /// over it.
    pub(super) fn on_row(&self, row: Div, target: AdminTarget, above: Pixels) -> Div {
        match self.held {
            Some(AdminTarget::Channel(_)) => self.halves(row, target, above),
            Some(AdminTarget::Category(_)) | None => row,
        }
    }

    /// A category goes over or under another one and its channels; `None`:
    /// those outside any, which stay first.
    pub(super) fn on_group(&self, group: Div, target: Option<AdminTarget>, above: Pixels) -> Div {
        match (self.held, target) {
            (Some(AdminTarget::Category(_)), Some(target)) => self.halves(group, target, above),
            (Some(AdminTarget::Category(_)), None) => {
                self.zone(group, Part::WholeTo(Pixels::ZERO), PlaceSpot::First)
            }
            (Some(AdminTarget::Channel(_)) | None, _) => group,
        }
    }

    /// Over the list, a row goes to its top. `below`: room down to the list.
    pub(super) fn over_the_list(&self, element: Div, below: Pixels) -> Div {
        self.zone(element, Part::WholeTo(below), PlaceSpot::First)
    }

    /// Under the list, it goes to its end. `above`: room up to the list.
    pub(super) fn under_the_list(&self, element: Div, above: Pixels) -> Div {
        self.zone(element, Part::WholeFrom(above), PlaceSpot::Last)
    }

    fn halves(&self, element: Div, target: AdminTarget, above: Pixels) -> Div {
        let element = self.zone(element, Part::Upper(above), PlaceSpot::Before(target));
        self.zone(element, Part::Lower, PlaceSpot::After(target))
    }

    /// Lets the row go at `spot` over this part of `element`, the line shown
    /// only if it would move.
    fn zone(&self, element: Div, part: Part, spot: PlaceSpot) -> Div {
        let Some(held) = self.held else {
            return element;
        };
        let t = self.ctx.theme;
        let whole = || div().absolute().left_0().right_0();
        let none = Pixels::ZERO;
        let (place, above, below, line_at_top) = match part {
            Part::Upper(above) => (whole().top_0().h_1_2(), above, none, true),
            Part::Lower => (whole().bottom_0().h_1_2(), none, none, false),
            Part::WholeFrom(above) => (whole().inset_0(), above, none, true),
            Part::WholeTo(below) => (whole().inset_0(), none, below, false),
        };
        let moves = self.view.moves(held, spot);
        let (thick, ink) = (t.size.border_thick, t.color.accent);
        let intents = self.ctx.intents.clone();
        let zone = div()
            .absolute()
            .left_0()
            .right_0()
            .top(-above)
            .bottom(-below)
            .drag_over::<DraggedPlace>(move |style, _, _, _| match (moves, line_at_top) {
                (false, _) => style,
                (true, true) => style.border_t(thick).border_color(ink),
                (true, false) => style.border_b(thick).border_color(ink),
            })
            .on_drop(move |dragged: &DraggedPlace, _, _| {
                intents.send(act(AdminChannelIntent::Drop(dragged.target, spot)));
            });
        element.relative().child(place.child(zone))
    }
}

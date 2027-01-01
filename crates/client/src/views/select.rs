//! Dropdown (F484): the current value and an arrow; a click opens the list,
//! the current value ticked.
//!
//! To add one to a view:
//! 1. in `client-core`, build its [`SelectView`] with `AppModel::select`: a
//!    [`SelectId`](disvoice_client_core::app::SelectId) of its own on the
//!    screen, a title, the current value (offered or not), the values, how
//!    to name one, and the `Intent` that choosing one sends;
//! 2. here, draw it with [`select`].
//!
//! Nothing else to write: the model keeps the single open list and its
//! highlight, closes it, and receives the chosen `Intent` as if a button had
//! sent it. The root gives the open list the keyboard through [`OpenList`].
//!
//! Never inside an element that already floats (member card, another menu):
//! gpui panics on a `deferred` inside a `deferred`.

use std::cell::Cell;

use disvoice_client_core::app::{
    Intent, OpenSelectView, SelectIntent, SelectOptionView, SelectView,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Div, FocusHandle, Hsla, InteractiveElement as _, KeyDownEvent, Keystroke, MouseDownEvent,
    ParentElement as _, Pixels, ScrollHandle, SharedString, Size, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, anchored, div, point, svg,
};

use super::Ctx;
use super::controls::{by_tab, tool_button};
use super::widgets::{caption, clickable, floating_menu, one_line, raised};
use crate::icons;
use crate::theme::Theme;

/// Rows shown at most; the half row says that the list goes on.
const MAX_ROWS: f32 = 10.5;

/// The open list of the window, held by the root: its keyboard focus and its
/// scroll.
pub(crate) struct OpenList {
    focus: FocusHandle,
    /// What had the focus before the list: a field reached by a click, which
    /// the model does not know, gets it back.
    before: Cell<Option<FocusHandle>>,
    /// Size of the window at this draw.
    pub(crate) window: Cell<Size<Pixels>>,
    scroll: ScrollHandle,
    /// What the scroll was last placed for: it then stays where the wheel
    /// puts it.
    revealed: Cell<Option<(OpenSelectView, Pixels)>>,
}

impl OpenList {
    pub(crate) fn new(focus: FocusHandle) -> Self {
        Self {
            focus,
            before: Cell::default(),
            window: Cell::default(),
            scroll: ScrollHandle::new(),
            revealed: Cell::default(),
        }
    }

    /// Gives the keyboard to the list.
    pub(crate) fn take_focus(&self, window: &mut Window, cx: &App) {
        if !self.focus.is_focused(window) {
            self.before.set(window.focused(cx));
        }
        window.focus(&self.focus);
    }

    /// The model moved the focus itself: closing the list must not undo it.
    pub(crate) fn forget_focus(&self) {
        self.before.set(None);
    }

    /// Gives the focus back to what had it before the list; `false` when the
    /// model decides.
    pub(crate) fn give_focus_back(&self, window: &mut Window) -> bool {
        let before = self.before.take();
        if let Some(before) = &before {
            window.focus(before);
        }
        before.is_some()
    }

    /// Scrolls to the highlighted value when it, or the height of the list,
    /// has just changed; a new opening starts from the top.
    fn reveal(&self, open: OpenSelectView, row: Pixels, height: Pixels) {
        let before = self.revealed.replace(Some((open, height)));
        if before == Some((open, height)) {
            return;
        }
        let same_opening = before.is_some_and(|(before, _)| before.number == open.number);
        let offset = if same_opening {
            self.scroll.offset().y
        } else {
            Pixels::ZERO
        };
        let offset = match open.highlighted {
            Some(place) => revealed_offset(offset, place, row, height),
            None => offset,
        };
        self.scroll.set_offset(point(Pixels::ZERO, offset));
    }
}

/// The dropdown under its title, as wide as its value; dimmed and without a
/// click when it has nothing to offer.
pub(crate) fn select(view: &SelectView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(t.space.xs)
        .child(caption(view.title.clone(), t))
        .child(with_list(closed(view, ctx), view, ctx).max_w_full())
}

/// The dropdown without its title, as wide as the place its row gives it.
pub(crate) fn select_in_row(view: &SelectView, ctx: &Ctx) -> Div {
    with_list(closed(view, ctx).w_full().justify_between(), view, ctx)
}

/// The same in the settings of a place (F612): its value in this `tint`, and
/// reached by Tab.
pub(crate) fn select_from(view: &SelectView, tint: Hsla, ctx: &Ctx) -> Div {
    let closed = closed(view, ctx).w_full().justify_between();
    with_list(by_tab(closed.text_color(tint), ctx.theme), view, ctx)
}

/// A "+" instead of the current value, for a list that adds something: `view`
/// has no value, and its title is the tooltip.
pub(crate) fn select_to_add(view: &SelectView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let id = SharedString::from(format!("select-{}", view.id.as_str()));
    let button = tool_button(id, icons::PLUS, &view.title, t);
    let button = match view.opening() {
        Some(opening) => button.on_click(ctx.intents.on_click_here(opening)),
        None => button,
    };
    with_list(by_tab(button, t), view, ctx)
}

/// The closed dropdown, its list under it once open.
fn with_list(closed: Stateful<Div>, view: &SelectView, ctx: &Ctx) -> Div {
    let list = view.open.map(|open| list(view, open, ctx));
    div().relative().child(closed).children(list)
}

/// The current value and the arrow.
fn closed(view: &SelectView, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let base = div()
        .id(SharedString::from(format!("select-{}", view.id.as_str())))
        .flex()
        .items_center()
        .gap(t.space.md)
        .px(t.space.lg)
        .py(t.space.xs)
        .rounded(t.radius.sm)
        .border(t.size.border)
        .border_color(t.color.border_strong)
        .bg(t.color.field)
        .text_size(t.text.sm)
        .text_color(t.color.text)
        .font_weight(t.weight.medium)
        .child(one_line(view.value.clone()))
        .child(
            svg()
                .path(icons::CHEVRON_DOWN)
                .size(t.size.icon_sm)
                .flex_none()
                .text_color(t.color.secondary),
        );
    let on_click = view
        .opening()
        .map(|opening| ctx.intents.on_click_here(opening));
    clickable(base, on_click, t)
}

/// The open list under the button, pushed back inside the window by gpui. A
/// left press outside only closes it: it is stopped before what is under it,
/// the button included, but not before the title bar (F556).
fn list(view: &SelectView, open: OpenSelectView, ctx: &Ctx) -> gpui::Deferred {
    let t = ctx.theme;
    let state = ctx.open_list;
    let row = t.size.select_row;
    let around = (t.space.md + t.space.xs + t.size.border) * 2.;
    let height = list_height(view.options.len(), row, state.window.get().height, around);
    state.reveal(open, row, height);
    let (keys, outside) = (ctx.intents.clone(), ctx.intents.clone());
    let zones = ctx.title_zones.clone();
    let body = raised(t)
        .occlude()
        .min_w(t.size.select_menu)
        .max_w(t.size.select_menu * 2.)
        .p(t.space.xs)
        .rounded(t.radius.xl)
        .track_focus(&state.focus)
        .on_key_down(move |event: &KeyDownEvent, _, cx| {
            if let Some(action) = key_action(&event.keystroke) {
                cx.stop_propagation();
                keys.send(Intent::Select(action));
            }
        })
        .on_mouse_down_out(move |event: &MouseDownEvent, window, cx| {
            zones.press_outside(event, window, cx);
            outside.send(Intent::Select(SelectIntent::Close));
        })
        .child(
            div()
                .id("select-list")
                .flex()
                .flex_col()
                .h(height)
                .overflow_y_scroll()
                .track_scroll(&state.scroll)
                .children(view.options.iter().enumerate().map(|(place, option)| {
                    value(place, option, open.highlighted == Some(place), ctx)
                })),
        );
    floating_menu(
        div().absolute().top_full().left_0().mt(t.space.xs).child(
            anchored()
                .snap_to_window_with_margin(t.space.md)
                .child(body),
        ),
    )
}

/// A value of the list, ticked when it is the current one; greyed, with the
/// reason and without a click, when it cannot be chosen.
fn value(place: usize, option: &SelectOptionView, highlighted: bool, ctx: &Ctx) -> Stateful<Div> {
    let t: &Theme = ctx.theme;
    let hovering = ctx.intents.clone();
    let row = div()
        .id(("select-value", place))
        .flex()
        .flex_none()
        .items_center()
        .gap(t.space.md)
        .h(t.size.select_row)
        .px(t.space.lg)
        .rounded(t.radius.md)
        .text_size(t.text.md)
        .text_color(t.color.text)
        .child(
            one_line(option.label.clone())
                .flex_1()
                .when(option.intent.is_err(), |name| {
                    name.opacity(t.opacity.disabled)
                }),
        )
        .children(option.intent.as_ref().err().map(|why| {
            // Whole: the name leaves it the room.
            caption(why.clone(), t).flex_none()
        }))
        .children(
            option
                .chosen
                .then(|| div().text_color(t.color.accent_text).child("\u{2713}")),
        );
    if option.intent.is_err() {
        return row;
    }
    row.cursor_pointer()
        .when(highlighted, |row| row.bg(t.color.hover))
        // On every move, not on entering: an arrow key may have moved the
        // highlight away from under the pointer.
        .on_mouse_move(move |_, _, _| {
            if !highlighted {
                hovering.send(Intent::Select(SelectIntent::Highlight(place)));
            }
        })
        .on_click(
            ctx.intents
                .on_click_here(Intent::Select(SelectIntent::Choose(place))),
        )
}

/// What a key does in the open list; Escape goes through the root, like
/// everywhere.
fn key_action(key: &Keystroke) -> Option<SelectIntent> {
    let held = key.modifiers;
    if held.control || held.alt || held.shift || held.platform {
        return None;
    }
    match key.key.as_str() {
        "up" => Some(SelectIntent::Previous),
        "down" => Some(SelectIntent::Next),
        "enter" => Some(SelectIntent::Confirm),
        _ => None,
    }
}

/// Height of a list of `rows` rows of `row`: all of them if they fit, no more
/// than [`MAX_ROWS`] nor than a window of `window` allows with `around` left
/// for the frame and the margins; never less than a row.
fn list_height(rows: usize, row: Pixels, window: Pixels, around: Pixels) -> Pixels {
    (row * rows)
        .min(row * MAX_ROWS)
        .min(window - around)
        .max(row)
}

/// Scroll offset (zero or negative) nearest to `offset` that shows the whole
/// row at `place` in a list `height` high.
fn revealed_offset(offset: Pixels, place: usize, row: Pixels, height: Pixels) -> Pixels {
    let top = row * place;
    // Its bottom above the end of the list, then its top below the start.
    offset.min(height - (top + row)).max(-top)
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;

    const ROW: Pixels = px(30.);

    /// F484: a short list is shown whole, a long one is cut and scrolls, and
    /// neither is taller than the window.
    #[test]
    fn the_list_never_leaves_the_window() {
        let height = |rows, window| list_height(rows, ROW, px(window), px(20.));
        assert_eq!(height(3, 800.), px(90.));
        assert_eq!(height(50, 800.), px(315.));
        assert_eq!(height(50, 200.), px(180.));
        assert_eq!(height(3, 80.), px(60.));
        assert_eq!(height(3, 10.), ROW);
    }

    /// F484: the highlighted row is brought into view, and the list does not
    /// move when it already is.
    #[test]
    fn the_highlighted_value_is_scrolled_into_view() {
        let place = |offset, place| revealed_offset(px(offset), place, ROW, px(100.));
        assert_eq!(place(0., 0), px(0.));
        assert_eq!(place(0., 2), px(0.));
        assert_eq!(place(0., 3), px(-20.));
        assert_eq!(place(-20., 1), px(-20.));
        assert_eq!(place(-60., 1), px(-30.));
        assert_eq!(place(0., 9), px(-200.));
    }

    /// F484: arrows and Enter act on the list; a shortcut or another key
    /// does not.
    #[test]
    fn arrows_and_enter_act_on_the_list() {
        let action = |keys| key_action(&Keystroke::parse(keys).expect("key"));
        assert_eq!(action("up"), Some(SelectIntent::Previous));
        assert_eq!(action("down"), Some(SelectIntent::Next));
        assert_eq!(action("enter"), Some(SelectIntent::Confirm));
        for keys in ["shift-enter", "secondary-up", "a", "escape", "tab"] {
            assert_eq!(action(keys), None, "{keys}");
        }
    }
}

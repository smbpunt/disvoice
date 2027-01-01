//! Boxes to tick: alone ([`check_rows`]), or unfolded under the setting whose
//! value they are ([`check_list`], F604). Always in the panel, in the order of
//! the page: nothing floats, so it scrolls with the rest and no layer is
//! painted inside another. A box ticked by something else is greyed and says
//! why.

use disvoice_client_core::app::{CheckListView, CheckRowView, CheckState, Intent};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Div, Hsla, InteractiveElement as _, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div, svg,
};

use super::Pen;
use super::controls::by_tab;
use super::widgets::caption;
use crate::icons;
use crate::theme::Theme;

/// What a setting shows besides its name, its value and its boxes.
pub(super) struct Beside {
    /// Colour of the value: greyed when it is set elsewhere.
    pub(super) value: Hsla,
    /// At the end of the line of the name: where it comes from.
    pub(super) origin: Option<Div>,
}

/// A setting, what is ticked in short, and its boxes once unfolded. A press on
/// it, Enter or Space unfolds or folds it; the model folds it on Escape.
pub(super) fn check_list(view: &CheckListView, beside: Beside, pen: Pen<'_>) -> Div {
    let t = pen.theme;
    let title = div()
        .flex_1()
        .min_w_0()
        .whitespace_normal()
        .text_size(t.text.sm)
        .text_color(t.color.secondary)
        .child(SharedString::from(view.title.clone()));
    let rows = view.rows.as_ref();
    div()
        .flex()
        .flex_col()
        .gap(t.space.sm)
        .child(
            div()
                .flex()
                .items_center()
                .gap(t.space.md)
                .child(title)
                .children(beside.origin),
        )
        .child(value(view, pen).text_color(beside.value))
        .children(rows.map(|rows| check_rows(view.id.as_str(), rows, pen)))
}

/// What is ticked, and the arrow that says whether the list is unfolded.
fn value(view: &CheckListView, pen: Pen<'_>) -> Stateful<Div> {
    let t = pen.theme;
    let arrow = match view.rows {
        Some(_) => icons::CHEVRON_DOWN,
        None => icons::CHEVRON_RIGHT,
    };
    let name = format!("check-list-{}", view.id.as_str());
    let selector = name.clone();
    let field = div()
        .id(SharedString::from(name))
        .debug_selector(move || selector)
        .flex()
        .items_center()
        .gap(t.space.md)
        .px(t.space.lg)
        .py(t.space.sm)
        .rounded(t.radius.lg)
        .border(t.size.border)
        .border_color(t.color.border_strong)
        .bg(t.color.field)
        .text_size(t.text.sm)
        .cursor_pointer()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(SharedString::from(view.value.clone())),
        )
        .child(
            svg()
                .path(arrow)
                .flex_none()
                .size(t.size.icon_sm)
                .text_color(t.color.muted),
        )
        .on_click(pen.intents.on_click(view.fold()));
    by_tab(field, t)
}

/// The boxes `rows`, one under the other. `list`: a name of its own on the
/// page. Tab goes from one that can be pressed to the next; Enter and Space
/// tick it or untick it.
pub(super) fn check_rows(list: &str, rows: &[CheckRowView], pen: Pen<'_>) -> Div {
    div()
        .flex()
        .flex_col()
        .children(rows.iter().map(|row| check_row(list, row, pen)))
}

fn check_row(list: &str, view: &CheckRowView, pen: Pen<'_>) -> Stateful<Div> {
    let t = pen.theme;
    let (ticked, press, reason) = match &view.state {
        CheckState::Off(tick) => (false, Some(tick), None),
        CheckState::On(untick) => (true, Some(untick), None),
        CheckState::Held(reason) => (true, None, Some(reason)),
    };
    // Its name, not its rank: the keyboard stays on it when the list changes.
    let name = format!("check-{list}-{}", view.label);
    let selector = name.clone();
    let label = div()
        .whitespace_normal()
        .child(SharedString::from(view.label.clone()));
    let texts = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .child(label)
        .children(reason.map(|why| caption(why.clone(), t).whitespace_normal()));
    let row = div()
        .id(SharedString::from(name))
        .debug_selector(move || selector)
        .flex()
        .items_center()
        .gap(t.space.md)
        .px(t.space.sm)
        .py(t.space.xs)
        .rounded(t.radius.sm)
        .border(t.size.border)
        .border_color(t.color.transparent)
        .text_size(t.text.sm)
        .child(tick_box(ticked, press.is_none(), t))
        .children(
            view.color
                .map(|color| super::role_pill::dot(t.color.named(color), t)),
        )
        .child(texts);
    match press {
        Some(intent) => pressed(row, intent, pen),
        None => row.text_color(t.color.muted),
    }
}

fn pressed(row: Stateful<Div>, intent: &Intent, pen: Pen<'_>) -> Stateful<Div> {
    let t = pen.theme;
    let hover = t.color.hover;
    let row = row
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .on_click(pen.intents.on_click(intent.clone()));
    by_tab(row, t)
}

/// The box alone.
fn tick_box(ticked: bool, greyed: bool, t: &Theme) -> Div {
    let c = &t.color;
    let (background, edge) = match ticked {
        true => (c.solid, c.solid),
        false => (c.field, c.border_strong),
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(t.size.square_icon)
        .rounded(t.radius.xs)
        .border(t.size.border)
        .border_color(edge)
        .bg(background)
        .when(greyed, |all| all.opacity(t.opacity.disabled))
        .children(ticked.then(|| {
            svg()
                .path(icons::CHECK)
                .size(t.size.icon_sm)
                .text_color(c.on_solid)
        }))
}

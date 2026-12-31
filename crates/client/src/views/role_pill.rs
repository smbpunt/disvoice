//! A role in a pill: its colour, its name and, where I may take it away, a
//! cross (F594, F616).

use disvoice_client_core::app::PillView;
use gpui::{
    Div, Hsla, InteractiveElement as _, ParentElement as _, SharedString, Styled as _, div,
};

use super::Pen;
use super::controls::cross;
use crate::theme::Theme;

/// The pill. `id`: a name of its own on the page, that of the member and of
/// the role. A long name is cut where there is no room; in a row of pills, the
/// row wraps.
// Only the tests draw it until T272.
#[cfg_attr(not(test), expect(dead_code))]
pub(super) fn role_pill(id: &str, view: &PillView, pen: Pen<'_>) -> Div {
    let t = pen.theme;
    let selector = format!("pill-{id}");
    let name = div()
        .min_w_0()
        .truncate()
        .child(SharedString::from(view.label.clone()));
    let remove = view.remove.as_ref().map(|(hint, intent)| {
        let id = format!("pill-remove-{id}");
        let selector = id.clone();
        let taken = pen.intents.on_click(intent.clone());
        cross(SharedString::from(id), hint, taken, t)
            .debug_selector(move || selector)
            .rounded_full()
    });
    div()
        .debug_selector(move || selector)
        .flex()
        .items_center()
        .max_w_full()
        .gap(t.space.sm)
        .px(t.space.md)
        .rounded_full()
        .border(t.size.border)
        .border_color(t.color.border_strong)
        .bg(t.color.field)
        .text_size(t.text.sm)
        .child(dot(t.color.named(view.color), t))
        .child(name)
        .children(remove)
}

/// The dot of a colour.
pub(super) fn dot(color: Hsla, t: &Theme) -> Div {
    div().flex_none().size(t.space.md).rounded_full().bg(color)
}

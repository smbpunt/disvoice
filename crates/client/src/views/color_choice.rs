//! The choice of a colour among the nine of a role (F592).

use disvoice_client_core::app::{Intent, NamedColor};
use disvoice_client_core::i18n::Lang;
use gpui::{
    Div, InteractiveElement as _, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Pen;
use super::controls::by_tab;
use crate::tooltip::Tooltip;

/// The nine colours side by side, `chosen` with a ring; `pick` says what a
/// press sends. `id`: a name of its own on the page. Tab goes from one to the
/// next, Enter and Space choose it.
// Only the tests draw it until T270.
#[cfg_attr(not(test), expect(dead_code))]
pub(super) fn color_choice(
    id: &str,
    chosen: NamedColor,
    pick: impl Fn(NamedColor) -> Intent,
    lang: Lang,
    pen: Pen<'_>,
) -> Div {
    let swatches = NamedColor::ALL.map(|color| {
        swatch(id, color, color == chosen, pen)
            .tooltip(Tooltip::text(color.name(lang).to_owned()))
            .on_click(pen.intents.on_click(pick(color)))
    });
    div()
        .flex()
        .flex_wrap()
        .gap(pen.theme.space.xs)
        .children(swatches)
}

/// A colour: its own ring says that it is the chosen one, the one around it
/// that it has the keyboard.
fn swatch(id: &str, color: NamedColor, chosen: bool, pen: Pen<'_>) -> Stateful<Div> {
    let t = pen.theme;
    let ring = match chosen {
        true => t.color.text,
        false => t.color.transparent,
    };
    let name = format!("{id}-{color:?}");
    let selector = name.clone();
    let inner = div()
        .rounded_full()
        .border(t.size.border_thick)
        .border_color(ring)
        .p(t.space.hair)
        .child(
            div()
                .size(t.size.icon)
                .rounded_full()
                .bg(t.color.named(color)),
        );
    let button = div()
        .id(SharedString::from(name))
        .debug_selector(move || selector)
        .flex_none()
        .rounded_full()
        .border(t.size.border)
        .border_color(t.color.transparent)
        .cursor_pointer()
        .child(inner);
    by_tab(button, t)
}

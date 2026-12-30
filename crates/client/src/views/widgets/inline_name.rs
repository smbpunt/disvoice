//! The name of a row, its pencil, and the field that replaces it in place
//! (F568). The list draws the name as it likes and gives its [`NameView`];
//! everything else is here, the same in every list.

use disvoice_client_core::app::{GestureIntent, Intent, NameFieldView, NameView, PencilView};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Div, InteractiveElement as _, MouseButton, ParentElement as _, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, deferred, div, svg,
};

use super::press::pressable;
use super::{MENU_LAYER, error_text, raised};
use crate::icons;
use crate::intents::Intents;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Where the row is drawn: how a refusal shows without moving it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ground {
    /// In a page: the reason floats over the rows below.
    Page,
    /// The same in a narrow cell (F588): the field takes the room there is.
    Cell,
    /// In something already painted over the page (the card of a member):
    /// GPUI refuses a second such layer, the reason goes under the field.
    Floating,
}

/// `name` as the list draws it, with its pencil on its right; or, while it is
/// changed, `field` in its place, the height of the row unchanged. `field` is
/// `ctx.input(Field::Rename, cx)`.
///
/// The field may be wider than the name: the commands of the row stand at its
/// right end, after a `flex_1`, so that they do not move between the press that
/// closes the field and its release.
pub(crate) fn inline_name(
    name: Div,
    view: &NameView,
    field: AnyElement,
    ground: Ground,
    intents: &Intents,
    t: &Theme,
) -> Div {
    let row = div().flex().items_center().min_w_0().gap(t.space.md);
    let row = match &view.editing {
        Some(editing) => row.child(edited(name, editing, field, ground, intents, t)),
        None => row.child(name.min_w_0()),
    };
    // Hidden, it keeps its room, so that nothing moves.
    let pencil = view.pencil.as_ref().map(|view| pencil(view, intents, t));
    row.children(pencil.map(|pencil| match view.editing {
        Some(_) => pencil.invisible(),
        None => pencil,
    }))
}

/// The field over the name, which stays there unseen for its height. A press
/// out of it leaves it, before the click does what it aims at.
fn edited(
    name: Div,
    view: &NameFieldView,
    field: AnyElement,
    ground: Ground,
    intents: &Intents,
    t: &Theme,
) -> Div {
    let (intents, target) = (intents.clone(), view.target.clone());
    let field = div()
        .debug_selector(|| "name-field".into())
        .w_full()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down_out(move |_, _, _| {
            intents.send(Intent::Gesture(GestureIntent::LeaveName(target.clone())));
        })
        .child(field);
    let place = div()
        .relative()
        .w_full()
        .map(|place| match ground {
            Ground::Page => place.min_w(t.size.folder_menu),
            // Narrow: the field takes the room there is.
            Ground::Cell | Ground::Floating => place.min_w_0(),
        })
        .child(name.invisible())
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .child(field),
        );
    let Some(reason) = error_text(view.error.as_ref(), t) else {
        return place;
    };
    let reason = reason.debug_selector(|| "name-refusal".into());
    match ground {
        Ground::Page | Ground::Cell => place.child(
            deferred(
                raised(t)
                    .absolute()
                    .top_full()
                    .left_0()
                    .w_full()
                    .mt(t.space.sm)
                    .px(t.space.md)
                    .py(t.space.sm)
                    .rounded(t.radius.md)
                    .child(reason),
            )
            .with_priority(MENU_LAYER),
        ),
        Ground::Floating => div()
            .flex()
            .flex_col()
            .gap(t.space.sm)
            .flex_1()
            .min_w_0()
            .child(place)
            .child(reason),
    }
}

fn pencil(view: &PencilView, intents: &Intents, t: &Theme) -> Stateful<Div> {
    let hover = t.color.hover;
    let button = div()
        .id(SharedString::from(format!("pencil-{:?}", view.target)))
        .debug_selector(|| "pencil".into())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .p(t.space.xs)
        .rounded(t.radius.sm)
        .border_color(t.color.transparent)
        .hover(move |style| style.bg(hover))
        .child(
            svg()
                .path(icons::PENCIL)
                .size(t.size.icon_sm)
                .text_color(t.color.muted),
        )
        .tooltip(Tooltip::text(view.hint.clone()));
    let edit = Intent::Gesture(GestureIntent::EditName(view.target.clone()));
    pressable(button, edit, intents, t)
}

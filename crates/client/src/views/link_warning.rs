//! "Open this link in your browser?" with the whole address, "Open" and
//! "Cancel": the warning of the profile links, inside the member card
//! (F295), and of the link previews, in a window of its own (F387). With
//! the links of a message's text (`rich_text.rs`), the only place that
//! hands an address to the system browser: the one of the view, which the
//! model read in the profile or in the preview (F427).

use disvoice_client_core::app::{CardButtonView, LinkWarningView};
use gpui::{
    AnyElement, App, ClickEvent, Div, IntoElement as _, ParentElement as _, SharedString,
    Styled as _, Window, div,
};

use super::Ctx;
use super::modals::{self, card};
use super::widgets::{ButtonKind, button};

/// Question, address and buttons, inside a frame of the member card.
pub(crate) fn content(view: &LinkWarningView, ctx: &Ctx) -> [AnyElement; 3] {
    [
        SharedString::from(view.question.clone()).into_any_element(),
        address(view, ctx).into_any_element(),
        buttons(view, ctx).into_any_element(),
    ]
}

/// The warning of a preview, in the centered card of the windows,
/// "Cancel" then "Open" at the bottom right as in the other windows.
pub(crate) fn dialog(view: &LinkWarningView, ctx: &Ctx) -> Div {
    card(&view.question, ctx.theme)
        .child(address(view, ctx))
        .child(
            modals::buttons(ctx.theme)
                .child(cancel(&view.cancel, ctx))
                .child(open_link(&view.open, &view.address, ctx)),
        )
}

/// The whole address, in monospace, wrapped rather than cut.
fn address(view: &LinkWarningView, ctx: &Ctx) -> Div {
    div()
        .font_family(ctx.theme.font.mono)
        .whitespace_normal()
        .child(SharedString::from(view.address.clone()))
}

/// "Open" then "Cancel", under the address in the member card.
fn buttons(view: &LinkWarningView, ctx: &Ctx) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap(ctx.theme.space.sm)
        .child(open_link(&view.open, &view.address, ctx))
        .child(cancel(&view.cancel, ctx))
}

/// "Open": the address goes to the system browser, then the warning
/// closes.
fn open_link(open: &CardButtonView, address: &str, ctx: &Ctx) -> gpui::Stateful<Div> {
    let (url, intents, done) = (address.to_owned(), ctx.intents.clone(), open.intent.clone());
    let handler = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
        cx.open_url(&url);
        intents.send(done.clone());
    };
    button(
        "link-warning-open",
        open.label.clone(),
        ButtonKind::Primary,
        Some(handler),
        ctx.theme,
    )
}

fn cancel(cancel: &CardButtonView, ctx: &Ctx) -> gpui::Stateful<Div> {
    button(
        "link-warning-cancel",
        cancel.label.clone(),
        ButtonKind::Secondary,
        Some(ctx.intents.on_click(cancel.intent.clone())),
        ctx.theme,
    )
}

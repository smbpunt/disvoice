//! The panel on the right of the administration page: the settings of what is
//! chosen in the list, a channel or anything else. Beside the list when the
//! window is wide enough, over it otherwise (F576). Never in a layer painted
//! after the rest: its dropdowns are, and GPUI refuses one inside another.

use disvoice_client_core::app::Intent;
use disvoice_client_core::i18n::AdminLabel;
use gpui::{
    Div, InteractiveElement as _, ParentElement as _, Pixels, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div, svg,
};

use super::Ctx;
use super::controls;
use super::widgets::{caption, error_text, panel, title_text};
use crate::icons;
use crate::theme::Theme;

/// Where the panel goes in the page, and its width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Place {
    /// A column of its own.
    Beside(Pixels),
    /// Over the list.
    Over(Pixels),
}

/// The place in a window `window` wide (F576).
pub(super) fn place(window: Pixels, t: &Theme) -> Place {
    let (least, most) = t.size.admin_panel;
    if window < t.size.admin_panel_beside {
        Place::Over(least)
    } else {
        let share = window * t.size.admin_panel_share;
        Place::Beside(share.clamp(least, most))
    }
}

/// The panel, `top` under the top of the page, with what [`settings`] made.
/// Nothing chosen: `empty` says what to choose where the panel has its own
/// place, and nothing is drawn over the list. What the server `refused` is at
/// the top of the list: over it, the panel says it too. `dim`: what the page
/// does to its commands while the server is away.
pub(super) fn column(
    shown: Option<Div>,
    empty: &str,
    refused: Option<&String>,
    top: Pixels,
    dim: impl FnOnce(Div) -> Div,
    ctx: &Ctx,
) -> Option<Div> {
    let t = ctx.theme;
    match place(ctx.open_list.window.get().width, t) {
        Place::Beside(width) => {
            let content = shown.unwrap_or_else(|| nothing_chosen(empty, t));
            Some(framed(dim(content), t).flex_none().w(width).h_full())
        }
        Place::Over(width) => shown.map(|content| {
            let refused = error_text(refused, t).map(|text| text.flex_none().whitespace_normal());
            let content = div()
                .flex()
                .flex_col()
                .gap(t.space.xl)
                .children(refused)
                .child(dim(content).flex_1().min_h_0());
            // Opaque: a panel lets what is under it show through.
            div()
                .absolute()
                .top(top)
                .right(t.space.md)
                .bottom(t.space.md)
                .w(width)
                .occlude()
                .rounded(t.radius.panel)
                .bg(t.color.background)
                .child(framed(content, t).size_full())
        }),
    }
}

/// The name of what is set and a line under it, the cross, which sends `close`,
/// then `body`, which scrolls. `id`: a name of its own for each thing set, so
/// that the next one starts from its top.
pub(super) fn settings(
    id: String,
    (name, under): (&str, &str),
    close: Intent,
    body: Div,
    ctx: &Ctx,
) -> Div {
    let t = ctx.theme;
    let scrolled = div()
        .id(SharedString::from(id))
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(body.flex_none());
    div()
        .flex()
        .flex_col()
        .gap(t.space.x2l)
        .child(header(name, under, close, ctx))
        .child(scrolled)
}

fn framed(content: Div, t: &Theme) -> Div {
    panel(t)
        .debug_selector(|| "settings".into())
        .flex()
        .flex_col()
        .px(t.space.x4l)
        .py(t.space.x4l)
        .child(content.flex_1().min_h_0())
}

fn nothing_chosen(text: &str, t: &Theme) -> Div {
    let gear = svg()
        .path(icons::SETTINGS)
        .size(t.size.icon_lg)
        .text_color(t.color.faint);
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(t.space.lg)
        .child(gear)
        .child(
            caption(text.to_owned(), t)
                .whitespace_normal()
                .text_center(),
        )
}

fn header(name: &str, under: &str, close: Intent, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let name = title_text(t.text.xl, t)
        .truncate()
        .child(SharedString::from(name.to_owned()));
    let texts = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(t.space.hair)
        .child(name)
        .child(caption(under.to_owned(), t).truncate());
    div()
        .flex()
        .flex_none()
        .items_start()
        .gap(t.space.md)
        .child(texts)
        .child(cross(close, ctx))
}

fn cross(close: Intent, ctx: &Ctx) -> Stateful<Div> {
    let label = AdminLabel::CloseSettings.text(ctx.lang);
    let close = ctx.intents.on_click(close);
    controls::cross("close-settings", label, close, ctx.theme)
        .debug_selector(|| "close-settings".into())
}

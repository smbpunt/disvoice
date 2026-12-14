//! GIFs of the library (F250, F251): a grid of fixed thumbnails, drawn by
//! visible rows, each in a box from the announced sides. Under the pointer
//! a GIF plays once the pointer stayed on it (only one at a time); a
//! click sends it. Every picture goes through the window's
//! picture cache; nothing here decodes.

use std::sync::Arc;

use disvoice_client_core::app::{
    GifCellView, GifIntent, GifListBody, GifListFooter, GifListView, Intent, ThumbnailView,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Div, InteractiveElement as _, IntoElement, MouseButton, ObjectFit,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, div, px, uniform_list,
};

use super::Ctx;
use super::attachments::{NearPictures, Part, PictureCache, cached, gif_key};
use super::controls::chip;
use super::widgets::keep_focus;
use crate::intents::Intents;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// GIFs per row of the grid.
const COLUMNS: usize = 3;

/// The list of the picker: the grid, or why it is empty, then what is
/// under it.
pub(crate) fn list(list: &GifListView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let body = match &list.body {
        GifListBody::Cells(cells) => grid(list.key, Arc::from(cells.as_slice()), ctx),
        GifListBody::Empty(text) => empty(text, t).h(t.emoji.grid_height).into_any_element(),
    };
    div()
        .flex()
        .flex_col()
        .gap(t.space.sm)
        .child(body)
        .children(footer(&list.footer, ctx))
}

/// Why the list has no GIF.
pub(crate) fn empty(text: &str, t: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .px(t.space.xl)
        .text_size(t.text.sm)
        .text_color(t.color.muted)
        .whitespace_normal()
        .child(SharedString::from(text.to_owned()))
}

/// Under the list: a page on its way, "See more", or "Retry".
pub(crate) fn footer(footer: &GifListFooter, ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    let row = div().flex().items_center().justify_center().gap(t.space.sm);
    let note = |text: &str| {
        div()
            .text_size(t.text.sm)
            .text_color(t.color.muted)
            .child(SharedString::from(text.to_owned()))
    };
    match footer {
        GifListFooter::Nothing => None,
        GifListFooter::Loading(text) => Some(row.child(note(text))),
        GifListFooter::More(action) => Some(
            row.child(
                chip(
                    "gif-more",
                    action.label.clone(),
                    false,
                    Some(ctx.intents.on_click_here(action.intent.clone())),
                    t,
                )
                .on_mouse_down(MouseButton::Left, keep_focus),
            ),
        ),
        GifListFooter::Failed { text, retry } => Some(
            row.child(note(text)).child(
                chip(
                    "gif-retry",
                    retry.label.clone(),
                    false,
                    Some(ctx.intents.on_click_here(retry.intent.clone())),
                    t,
                )
                .on_mouse_down(MouseButton::Left, keep_focus),
            ),
        ),
    }
}

/// Grid in rows of [`COLUMNS`]: only the visible rows are built. It
/// restarts from the top when the list changes.
fn grid(key: u64, cells: Arc<[GifCellView]>, ctx: &Ctx) -> AnyElement {
    let t = ctx.theme;
    let rows = cells.len().div_ceil(COLUMNS);
    let parts = Parts {
        intents: ctx.intents.clone(),
        pictures: ctx.pictures.clone(),
        near: ctx.near.clone(),
    };
    let id = SharedString::from(format!("gif-grid-{key}"));
    uniform_list(id, rows, move |range, _, cx| {
        let theme = crate::theme::current(cx);
        range
            .map(|row| {
                let start = row * COLUMNS;
                let end = (start + COLUMNS).min(cells.len());
                let row_cells = cells.get(start..end).unwrap_or_default();
                div()
                    .flex()
                    .gap(theme.space.xs)
                    .pb(theme.space.xs)
                    .children(row_cells.iter().map(|cell| cell_view(cell, &theme, &parts)))
            })
            .collect()
    })
    .h(t.emoji.grid_height)
    .into_any_element()
}

/// What each cell needs, moved into the grid.
struct Parts {
    intents: Intents,
    pictures: gpui::Entity<PictureCache>,
    near: NearPictures,
}

/// The still thumbnail of a GIF, or what stands for it.
pub(crate) fn still(
    cell: &GifCellView,
    pictures: &gpui::Entity<PictureCache>,
    t: &Theme,
) -> AnyElement {
    match &cell.thumbnail {
        ThumbnailView::Ready(_) => {
            let key = gif_key(Part::Thumbnail, cell.server, &cell.gif);
            let missing = SharedString::from(cell.name.clone());
            cached(key, pictures, ObjectFit::Contain)
                .with_fallback(move || missing.clone().into_any_element())
                .into_any_element()
        }
        ThumbnailView::Waiting => gpui::Empty.into_any_element(),
        ThumbnailView::Missing(label) => div()
            .text_size(t.text.xs)
            .text_color(t.color.muted)
            .child(SharedString::from(label.clone()))
            .into_any_element(),
    }
}

/// A GIF: its still thumbnail in its box, the animation over it while it
/// plays, its name in a tooltip; a click sends it.
fn cell_view(cell: &GifCellView, t: &Theme, parts: &Parts) -> AnyElement {
    parts.near.saw_gif(&cell.gif);
    let side = cell_side(t);
    let still = still(cell, &parts.pictures, t);
    let playing = cell.animation.as_ref().map(|_| {
        let key = gif_key(Part::Animation, cell.server, &cell.gif);
        div()
            .absolute()
            .inset_0()
            .child(cached(key, &parts.pictures, ObjectFit::Contain))
    });
    let (gif, intents, near) = (cell.gif.clone(), parts.intents.clone(), parts.near.clone());
    div()
        .id(SharedString::from(format!("gif-{}", cell.gif.as_str())))
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .w(side)
        .h(side)
        .flex_none()
        .overflow_hidden()
        .rounded(t.radius.md)
        .bg(t.color.field)
        .tooltip(Tooltip::text(cell.name.clone()))
        .on_mouse_down(MouseButton::Left, keep_focus)
        .cursor_pointer()
        .hover(|style| style.bg(t.color.hover))
        .on_click(
            parts
                .intents
                .on_click_here(Intent::Gifs(GifIntent::Send(cell.gif.clone()))),
        )
        .when(cell.plays, |frame| {
            frame
                .on_hover(move |hovered, _, cx| near.hover_gif(gif.clone(), *hovered, &intents, cx))
        })
        .child(
            div()
                .w(px(cell.width as f32).min(side))
                .h(px(cell.height as f32).min(side))
                .flex()
                .items_center()
                .justify_center()
                .child(still),
        )
        .children(playing)
        .into_any_element()
}

/// Side of a cell: the width of the picker shared by [`COLUMNS`].
fn cell_side(t: &Theme) -> gpui::Pixels {
    let gaps = t.space.xs * (COLUMNS as f32 - 1.0) + t.space.md * 2.0;
    (t.emoji.picker_width - gaps) / COLUMNS as f32
}

//! "GIF" tab of the administration (F251, F252, F588): state of the library
//! and its switch, "Import GIFs…" (several files at once, by the system
//! picker), where each imported file stands, then the search over the grid of
//! the GIFs, each with its name, its pencil and its trash. The server judges
//! each change; the client only says it.

use std::sync::Arc;

use disvoice_client_core::app::{
    AdminGifsView, Field, GifCellView, GifChangesView, GifIntent, GifListBody, GifListView,
    GifSearchView, Intent,
};
use gpui::{
    AnyElement, App, ClickEvent, Div, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, PathPromptOptions, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, px, svg, uniform_list,
};

use super::Ctx;
use super::attachments::{NearPictures, PictureCache};
use super::controls::{chip, cross};
use super::gif_picker;
use super::modals::buttons;
use super::widgets::{
    ButtonKind, Ground, Look, button, capitals, caption, confirm, error_text, inline_name,
};
use crate::icons;
use crate::intents::Intents;
use crate::text_input::TextInput;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Body of the tab.
pub(crate) fn gifs_tab(gifs: &AdminGifsView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.lg)
        .child(state(gifs, ctx))
        .children(gifs.hint.as_ref().map(|hint| caption(hint.clone(), t)))
        .children(error_text(gifs.error.as_ref(), t))
        .children(gifs.import.as_ref().map(|label| {
            buttons(t).child(button(
                "import-gifs",
                label.clone(),
                ButtonKind::Primary,
                Some(pick_gifs(ctx.intents.clone())),
                t,
            ))
        }))
        .children(imports(gifs, ctx))
        .children(gifs.search.as_ref().map(|view| search(view, ctx, cx)))
        .children(gifs.list.as_ref().map(|gifs| list(gifs, ctx, cx)))
}

/// State of the library and, for an admin, its switch.
fn state(gifs: &AdminGifsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(t.space.md)
        .child(capitals(&gifs.state, t))
        .children(gifs.toggle.as_ref().map(|toggle| {
            chip(
                "gif-library-toggle",
                toggle.label.clone(),
                false,
                Some(ctx.intents.on_click(toggle.intent.clone())),
                t,
            )
        }))
}

/// Where each imported file stands, and the cross that forgets the finished
/// ones (F571).
fn imports(gifs: &AdminGifsView, ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    if gifs.imports.is_empty() {
        return None;
    }
    let lines = gifs.imports.iter().map(|line| {
        div()
            .text_size(t.text.sm)
            .whitespace_normal()
            .child(SharedString::from(line.clone()))
    });
    let column = div().flex().flex_col().flex_1().min_w_0().gap(t.space.xs);
    let column = column.children(lines);
    let clear = gifs.clear_imports.as_ref().map(|clear| {
        let forget = ctx.intents.on_click(clear.intent.clone());
        cross("clear-gif-imports", &clear.label, forget, t)
            .debug_selector(|| "clear-imports".into())
    });
    Some(
        div()
            .flex()
            .items_start()
            .gap(t.space.sm)
            .child(column)
            .children(clear),
    )
}

/// The search over the grid: its field, and the cross that empties it.
fn search(view: &GifSearchView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let clear = view.clear.as_ref().map(|clear| {
        let empty = ctx.intents.on_click(clear.intent.clone());
        cross("clear-gif-search", &clear.label, empty, t).debug_selector(|| "clear-search".into())
    });
    div()
        .flex()
        .items_center()
        .gap(t.space.sm)
        .child(
            svg()
                .flex_none()
                .path(icons::SEARCH)
                .size(t.size.icon)
                .text_color(t.color.muted),
        )
        .child(
            div()
                .debug_selector(|| "gif-search".into())
                .w(t.search.bar_width)
                .child(ctx.input(Field::GifQuery, cx)),
        )
        .children(clear)
}

/// The grid, or why it is empty, in the height left; then "See more".
fn list(gifs: &GifListView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let body = match &gifs.body {
        GifListBody::Cells(cells) => grid(gifs.key, Arc::from(cells.as_slice()), ctx, cx),
        GifListBody::Empty(text) => gif_picker::empty(text, t).py(t.space.lg).into_any_element(),
    };
    div()
        .flex()
        .flex_col()
        .flex_grow()
        .gap(t.space.sm)
        .child(body)
        .children(gif_picker::footer(&gifs.footer, ctx))
}

/// What each cell needs, moved into the grid.
struct Parts {
    intents: Intents,
    pictures: Entity<PictureCache>,
    near: NearPictures,
    /// Field of the name being changed.
    name: Option<Entity<TextInput>>,
}

/// Grid in rows: only the visible ones are built, so only their thumbnails are
/// decoded. It restarts from the top when the list changes, never when a GIF is
/// renamed or deleted.
fn grid(key: u64, cells: Arc<[GifCellView]>, ctx: &Ctx, cx: &App) -> AnyElement {
    let t = ctx.theme;
    let columns = t.gif_grid.columns(ctx.open_list.window.get().width);
    let rows = cells.len().div_ceil(columns);
    let name = |input: &&Entity<TextInput>| input.read(cx).field() == Field::Rename;
    let parts = Parts {
        intents: ctx.intents.clone(),
        pictures: ctx.pictures.clone(),
        near: ctx.near.clone(),
        name: ctx.inputs.iter().find(name).cloned(),
    };
    let id = SharedString::from(format!("admin-gifs-{key}"));
    uniform_list(id, rows, move |range, _, cx| {
        let theme = crate::theme::current(cx);
        // GPUI builds the first row alone to measure it, wherever the grid is
        // scrolled: that one is not on screen.
        let on_screen = range.len() > 1 || rows == 1;
        range
            .map(|row| {
                let start = row * columns;
                let end = (start + columns).min(cells.len());
                let shown = cells.get(start..end).unwrap_or_default();
                if on_screen {
                    shown.iter().for_each(|cell| parts.near.saw_gif(&cell.gif));
                }
                let filler = (shown.len()..columns).map(|_| div().flex_1());
                div()
                    .w_full()
                    .flex()
                    .gap(theme.space.md)
                    .pb(theme.space.md)
                    .children(shown.iter().map(|cell| cell_view(cell, &parts, &theme)))
                    .children(filler)
            })
            .collect()
    })
    .debug_selector(|| "gif-grid".into())
    .flex_grow()
    .min_h(t.gif_grid.min_height)
    .into_any_element()
}

/// A GIF of the library: its fixed thumbnail, and under it what an admin
/// changes.
fn cell_view(cell: &GifCellView, parts: &Parts, t: &Theme) -> Div {
    let picture = div()
        .id(SharedString::from(format!(
            "admin-gif-{}",
            cell.gif.as_str()
        )))
        .flex()
        .items_center()
        .justify_center()
        .h(t.gif_grid.picture)
        .overflow_hidden()
        .rounded(t.radius.md)
        .bg(t.color.field)
        .tooltip(Tooltip::text(cell.name.clone()))
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .w(px(cell.width as f32))
                .h(px(cell.height as f32))
                .max_w_full()
                .max_h_full()
                .child(gif_picker::still(cell, &parts.pictures, t)),
        );
    div()
        .debug_selector(|| "gif-cell".into())
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .child(picture)
        .children(cell.changes.as_ref().map(|view| changes(view, parts, t)))
}

/// The name, its pencil, and the trash at the right end, which does not move.
fn changes(view: &GifChangesView, parts: &Parts, t: &Theme) -> Div {
    let name = div()
        .truncate()
        .text_size(t.text.sm)
        .child(SharedString::from(view.name.text.clone()));
    let field = parts.name.clone();
    let field = field.map_or_else(
        || gpui::Empty.into_any_element(),
        IntoElement::into_any_element,
    );
    let name = inline_name(name, &view.name, field, Ground::Cell, &parts.intents, t);
    div()
        .flex()
        .items_center()
        .gap(t.space.sm)
        .h(t.gif_grid.name)
        .child(name.flex_1())
        .child(confirm(&view.remove, Look::Trash, &parts.intents, t))
}

/// Native picker of several files to import.
fn pick_gifs(intents: Intents) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, _, cx| {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        let intents = intents.clone();
        cx.spawn(async move |_| {
            if let Ok(Ok(Some(paths))) = answer.await
                && !paths.is_empty()
            {
                intents.send(Intent::Gifs(GifIntent::Import(paths)));
            }
        })
        .detach();
    }
}

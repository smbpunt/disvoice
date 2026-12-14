//! "GIF" tab of the administration menu (F251, F252): state of the library
//! and its switch, "Import GIFs…" (several files at once, by the system
//! picker), where each imported file stands, then the GIFs with "Rename"
//! and "Remove". The server judges each import; the client only says it.

use std::sync::Arc;

use disvoice_client_core::app::{
    AdminGifsView, AdminView, Field, GifCellView, GifId, GifIntent, GifListBody, Intent,
};
use disvoice_client_core::i18n::Lang;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, Div, IntoElement, ParentElement as _, PathPromptOptions,
    SharedString, Styled as _, Window, div, uniform_list,
};

use super::Ctx;
use super::attachments::{NearPictures, PictureCache};
use super::controls::{chip, danger_chip};
use super::gif_picker;
use super::modals::buttons;
use super::widgets::{ButtonKind, button, caption, error_text};
use crate::intents::Intents;
use crate::theme::Theme;

/// Body of the tab.
pub(crate) fn gifs_tab(admin: &AdminView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let Some(gifs) = admin.gifs.as_ref() else {
        return div();
    };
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
        .children(gifs.rename.as_ref().map(|_| rename(ctx, cx)))
        .children(gifs.list.as_ref().map(|list| {
            let body = match &list.body {
                GifListBody::Cells(cells) => rows(list.key, gifs, Arc::from(cells.as_slice()), ctx),
                GifListBody::Empty(text) => {
                    gif_picker::empty(text, t).py(t.space.lg).into_any_element()
                }
            };
            div()
                .flex()
                .flex_col()
                .gap(t.space.sm)
                .child(body)
                .children(gif_picker::footer(&list.footer, ctx))
        }))
}

/// State of the library and its switch.
fn state(gifs: &AdminGifsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(t.space.md)
        .child(caption(gifs.state.to_uppercase(), t).font_weight(t.weight.semibold))
        .child(chip(
            "gif-library-toggle",
            gifs.toggle.label.clone(),
            false,
            Some(ctx.intents.on_click(gifs.toggle.intent.clone())),
            t,
        ))
}

/// Where each imported file stands, and "Clear".
fn imports(gifs: &AdminGifsView, ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    if gifs.imports.is_empty() {
        return None;
    }
    Some(
        div()
            .flex()
            .flex_col()
            .gap(t.space.xs)
            .children(gifs.imports.iter().map(|line| {
                div()
                    .text_size(t.text.sm)
                    .whitespace_normal()
                    .child(SharedString::from(line.clone()))
            }))
            .children(gifs.clear_imports.as_ref().map(|clear| {
                div().child(chip(
                    "clear-gif-imports",
                    clear.label.clone(),
                    false,
                    Some(ctx.intents.on_click(clear.intent.clone())),
                    t,
                ))
            })),
    )
}

/// The new name of the GIF being renamed, "Save" and "Cancel".
fn rename(ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let labels = disvoice_client_core::i18n::GifLabel::Save;
    let cancel = disvoice_client_core::i18n::GifLabel::Cancel;
    div()
        .flex()
        .items_center()
        .gap(t.space.sm)
        .child(div().flex_1().child(ctx.input(Field::GifName, cx)))
        .child(chip(
            "gif-rename-save",
            labels.text(ctx.lang),
            true,
            Some(ctx.intents.on_click(Intent::Gifs(GifIntent::ConfirmRename))),
            t,
        ))
        .child(chip(
            "gif-rename-cancel",
            cancel.text(ctx.lang),
            false,
            Some(ctx.intents.on_click(Intent::Gifs(GifIntent::CancelRename))),
            t,
        ))
}

/// What each row needs, moved into the list.
struct Parts {
    intents: Intents,
    pictures: gpui::Entity<PictureCache>,
    near: NearPictures,
    lang: Lang,
    renaming: Option<GifId>,
}

/// The GIFs of the library, one per row: only the visible rows are built,
/// so only their thumbnails are decoded. The list restarts from the top
/// when it changes.
fn rows(key: u64, gifs: &AdminGifsView, cells: Arc<[GifCellView]>, ctx: &Ctx) -> AnyElement {
    let parts = Parts {
        intents: ctx.intents.clone(),
        pictures: ctx.pictures.clone(),
        near: ctx.near.clone(),
        lang: ctx.lang,
        renaming: gifs.renaming.clone(),
    };
    let id = SharedString::from(format!("admin-gifs-{key}"));
    uniform_list(id, cells.len(), move |range, _, cx| {
        let theme = crate::theme::current(cx);
        range
            .filter_map(|index| cells.get(index))
            .map(|cell| row(cell, &parts, &theme))
            .collect()
    })
    .h(ctx.theme.emoji.grid_height)
    .into_any_element()
}

/// A GIF of the library: its fixed thumbnail, its name, "Rename" and
/// "Remove".
fn row(cell: &GifCellView, parts: &Parts, t: &Theme) -> Div {
    use disvoice_client_core::i18n::GifLabel;
    parts.near.saw_gif(&cell.gif);
    let id = cell.gif.as_str();
    let renaming = parts.renaming.as_ref() == Some(&cell.gif);
    let rename = Intent::Gifs(GifIntent::StartRename(cell.gif.clone()));
    let remove = Intent::Gifs(GifIntent::Remove(cell.gif.clone()));
    div()
        .flex()
        .items_center()
        .gap(t.space.sm)
        .pb(t.space.xs)
        .child(
            div()
                .size(t.emoji.cell)
                .flex_none()
                .overflow_hidden()
                .rounded(t.radius.sm)
                .bg(t.color.field)
                .child(gif_picker::still(cell, &parts.pictures, t)),
        )
        .child(
            div()
                .flex_1()
                .truncate()
                .text_size(t.text.sm)
                .when(renaming, |name| name.font_weight(t.weight.semibold))
                .child(SharedString::from(cell.name.clone())),
        )
        .child(chip(
            SharedString::from(format!("gif-rename-{id}")),
            GifLabel::Rename.text(parts.lang),
            renaming,
            Some(parts.intents.on_click(rename)),
            t,
        ))
        .child(danger_chip(
            SharedString::from(format!("gif-remove-{id}")),
            GifLabel::Remove.text(parts.lang),
            parts.intents.on_click(remove),
            t,
        ))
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

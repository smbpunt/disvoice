//! "Vos serveurs" tab (F173 to F178): title and sentence of the
//! arranged servers, sort, "Nouveau dossier", "Ajouter un serveur"; then
//! "Favoris", the folders, "Sans dossier" and the area that creates a
//! folder. Everything shown comes from [`LibraryView`]; a click or a
//! drop only sends an action.

mod card;
mod folder;

use disvoice_client_core::app::{
    DropTarget, Intent, LibraryCard, LibraryIntent, LibraryView, Section, SortMode,
};
use disvoice_client_core::i18n::{LibraryLabel, ServersLabel};
use gpui::{
    App, Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, svg,
};

use super::Ctx;
use super::controls::{tab, tab_bar};
use super::widgets::{ButtonKind, button, caption, heading, panel, title_text};
use crate::icons;
use card::DraggedCard;

/// Page of the tab, centered and scrolling.
pub(crate) fn render(library: &LibraryView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let favorites = (!library.favorites.is_empty()).then(|| favorites(&library.favorites, ctx));
    let column = div()
        .flex()
        .flex_col()
        .gap(t.space.x2l)
        .w_full()
        .max_w(t.size.library_page)
        .child(header(library, ctx))
        .children(favorites)
        .children(
            library
                .folders
                .iter()
                .map(|shown| folder::render(shown, ctx, cx)),
        )
        .child(folder::unfiled(&library.unfiled, ctx))
        .child(drop_zone(ctx));
    panel(t).flex().flex_1().min_w_0().h_full().child(
        div()
            .id("servers-page")
            .flex()
            .flex_col()
            .items_center()
            .size_full()
            .p(t.space.x5l)
            .overflow_y_scroll()
            .track_scroll(&ctx.scrolls.of("servers-page"))
            .child(column),
    )
}

/// Title, sentence, sort and buttons.
fn header(library: &LibraryView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    div()
        .flex()
        .flex_wrap()
        .items_end()
        .justify_between()
        .gap(t.space.x2l)
        .mb(t.space.md)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(t.space.md)
                .child(heading(ServersLabel::YourServers.text(ctx.lang), t))
                .child(
                    div()
                        .text_size(t.text.md)
                        .text_color(t.color.secondary)
                        .child(SharedString::from(library.summary.clone())),
                ),
        )
        .child(tools(library.sort, ctx))
}

/// "Trier", "Nouveau dossier" and "Ajouter un serveur".
fn tools(current: SortMode, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let sorts = SortMode::ALL.map(|sort| {
        tab(
            SharedString::from(format!("library-sort-{sort:?}")),
            LibraryLabel::SortMode(sort).text(ctx.lang),
            current == sort,
            ctx.intents
                .on_click(Intent::Library(LibraryIntent::Sort(sort))),
            t,
        )
    });
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(t.space.md)
        .child(caption(LibraryLabel::Sort.text(ctx.lang), t))
        .child(tab_bar(t).children(sorts))
        .child(new_folder(ctx))
        .child(button(
            "servers-add",
            ServersLabel::AddServer.text(ctx.lang),
            ButtonKind::Primary,
            Some(ctx.intents.on_click(Intent::OpenAddServer)),
            t,
        ))
}

/// "Nouveau dossier", with its icon.
fn new_folder(ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    button(
        "library-new-folder",
        LibraryLabel::NewFolder.text(ctx.lang),
        ButtonKind::Secondary,
        Some(
            ctx.intents
                .on_click(Intent::Library(LibraryIntent::NewFolder)),
        ),
        t,
    )
    .gap(t.space.md)
    .child(
        svg()
            .path(icons::FOLDER_PLUS)
            .size(t.size.icon)
            .text_color(t.color.text),
    )
}

/// "Favoris" section, without panel: nothing is dropped there.
fn favorites(shown: &[LibraryCard], ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .child(
            title_text(t.text.xl, t)
                .flex()
                .items_center()
                .gap(t.space.md)
                .text_color(t.color.text)
                .child(
                    svg()
                        .path(icons::STAR_FILLED)
                        .size(t.size.icon)
                        .text_color(t.color.accent),
                )
                .child(LibraryLabel::Favorites.text(ctx.lang)),
        )
        .child(cards(shown, Section::Favorites, ctx))
}

/// Cards of a section, side by side, wrapping when room is short.
fn cards(shown: &[LibraryCard], section: Section, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_wrap()
        .gap(t.space.xl)
        .children(shown.iter().map(|shown| card::render(shown, section, ctx)))
}

/// "Déposez un serveur ici pour créer un dossier" (F178).
fn drop_zone(ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let accent = t.color.accent;
    let intents = ctx.intents.clone();
    div()
        .id("library-drop-zone")
        .flex()
        .items_center()
        .justify_center()
        .h(t.size.header)
        .rounded(t.radius.card)
        .border(t.size.border_thick)
        .border_dashed()
        .border_color(t.color.border_strong)
        .text_size(t.text.lg)
        .text_color(t.color.secondary)
        .drag_over::<DraggedCard>(move |style, _, _, _| style.border_color(accent))
        .on_drop(move |dragged: &DraggedCard, _, _| {
            intents.send(Intent::Library(LibraryIntent::Drop(
                dragged.server,
                DropTarget::NewFolder,
            )));
        })
        .child(LibraryLabel::DropZone.text(ctx.lang))
}

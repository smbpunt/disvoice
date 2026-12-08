//! Dossiers et « Sans dossier » (F176, F178) : en-tête (replier, couleur,
//! nom ou champ du nom, nombre de serveurs, menu), cartes, et dépôt d'une
//! carte transmis au modèle.

use disvoice_client_core::app::{
    DropTarget, Field, FolderView, Intent, LibraryCard, LibraryIntent, Section, Tint,
};
use disvoice_client_core::i18n::LibraryLabel;
use gpui::{
    App, Div, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, div, svg,
};

use super::super::Ctx;
use super::super::widgets::{caption, error_text, floating_menu, panel, raised};
use super::card::DraggedCard;
use super::cards;
use crate::icons;
use crate::tooltip::Tooltip;

/// Panneau d'une section où l'on peut déposer une carte.
fn drop_panel(id: SharedString, target: DropTarget, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let accent = t.color.accent;
    let intents = ctx.intents.clone();
    panel(t)
        .id(id)
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .p(t.space.x3l)
        .drag_over::<DraggedCard>(move |style, _, _, _| style.border_color(accent))
        .on_drop(move |dragged: &DraggedCard, _, _| {
            intents.send(Intent::Library(LibraryIntent::Drop(dragged.server, target)));
        })
}

/// Un dossier.
pub(super) fn render(folder: &FolderView, ctx: &Ctx, cx: &App) -> impl IntoElement {
    let target = DropTarget::Folder(folder.id);
    let id = SharedString::from(format!("library-folder-{:?}", folder.id));
    drop_panel(id, target, ctx)
        .child(header(folder, ctx, cx))
        .children(
            (!folder.collapsed).then(|| cards(&folder.cards, Section::Folder(folder.id), ctx)),
        )
}

/// « Sans dossier » : on y dépose une carte pour la sortir de son dossier.
pub(super) fn unfiled(cards_shown: &[LibraryCard], ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    drop_panel("library-unfiled".into(), DropTarget::Unfiled, ctx)
        .child(
            div()
                .flex()
                .items_center()
                .gap(t.space.lg)
                .child(color_mark(t.color.faint, ctx))
                .child(title(LibraryLabel::Unfiled.text(ctx.lang), ctx)),
        )
        .child(cards(cards_shown, Section::Unfiled, ctx))
}

fn header(folder: &FolderView, ctx: &Ctx, cx: &App) -> impl IntoElement {
    let t = ctx.theme;
    let (chevron, fold) = if folder.collapsed {
        (icons::CHEVRON_RIGHT, LibraryLabel::Expand)
    } else {
        (icons::CHEVRON_DOWN, LibraryLabel::Collapse)
    };
    let action = |intent| ctx.intents.on_click(Intent::Library(intent));
    let name: Div = match &folder.renaming {
        Some(renaming) => div()
            .flex()
            .flex_col()
            .gap(t.space.xs)
            .w(t.size.folder_menu)
            .child(ctx.input(Field::FolderName, cx))
            .children(error_text(renaming.error.as_ref(), t)),
        None => title(&folder.name, ctx),
    };
    div()
        .relative()
        .flex()
        .items_center()
        .gap(t.space.lg)
        .child(icon_action(
            format!("library-collapse-{:?}", folder.id),
            chevron,
            fold.text(ctx.lang),
            action(LibraryIntent::ToggleCollapsed(folder.id)),
            ctx,
        ))
        .child(color_mark(t.color.tint(folder.color).ink, ctx))
        .child(name)
        .child(caption(folder.count.clone(), t))
        .child(div().flex_1())
        .child(icon_action(
            format!("library-menu-{:?}", folder.id),
            icons::ELLIPSIS,
            LibraryLabel::FolderMenu.text(ctx.lang),
            action(LibraryIntent::ToggleMenu(folder.id)),
            ctx,
        ))
        .children(folder.menu_open.then(|| floating_menu(menu(folder, ctx))))
}

/// Titre d'une section.
fn title(text: &str, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .truncate()
        .text_size(t.text.xl)
        .font_weight(t.weight.semibold)
        .text_color(t.color.text)
        .child(SharedString::from(text.to_owned()))
}

/// Petit carré de la couleur d'un dossier.
fn color_mark(color: Hsla, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex_none()
        .size(t.size.dot)
        .rounded(t.radius.xs)
        .bg(color)
}

/// Petit bouton d'icône sans cadre, avec son infobulle.
fn icon_action(
    id: String,
    icon: &'static str,
    tooltip: &'static str,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut App) + 'static,
    ctx: &Ctx,
) -> impl IntoElement {
    let t = ctx.theme;
    let hover = t.color.hover;
    let button = div()
        .id(SharedString::from(id))
        .flex_none()
        .p(t.space.sm)
        .rounded(t.radius.md)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .on_click(on_click)
        .child(
            svg()
                .path(icon)
                .size(t.size.icon)
                .text_color(t.color.secondary),
        );
    button.tooltip(Tooltip::text(tooltip))
}

/// Menu d'un dossier : « Renommer », « Couleur » (les cinq teintes) et
/// « Supprimer le dossier », sans confirmation (F176).
fn menu(folder: &FolderView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let id = folder.id;
    raised(t)
        .absolute()
        .top(t.size.header)
        .right_0()
        .w(t.size.folder_menu)
        .flex()
        .flex_col()
        .p(t.space.xs)
        .rounded(t.radius.xl)
        .child(menu_item(
            "rename",
            LibraryLabel::Rename,
            LibraryIntent::StartRename(id),
            ctx,
        ))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(t.space.lg)
                .py(t.space.sm)
                .text_size(t.text.md)
                .text_color(t.color.text)
                .child(LibraryLabel::Color.text(ctx.lang))
                .child(
                    div()
                        .flex()
                        .gap(t.space.sm)
                        .children(Tint::ALL.map(|tint| swatch(folder, tint, ctx))),
                ),
        )
        .child(
            menu_item(
                "delete",
                LibraryLabel::DeleteFolder,
                LibraryIntent::DeleteFolder(id),
                ctx,
            )
            .text_color(t.color.danger_text),
        )
}

fn menu_item(name: &str, label: LibraryLabel, intent: LibraryIntent, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let hover = t.color.hover;
    div()
        .id(SharedString::from(format!("library-menu-{name}")))
        .px(t.space.lg)
        .py(t.space.sm)
        .rounded(t.radius.md)
        .text_size(t.text.md)
        .cursor_pointer()
        .text_color(t.color.text)
        .hover(move |style| style.bg(hover))
        .child(label.text(ctx.lang))
        .on_click(ctx.intents.on_click(Intent::Library(intent)))
}

/// Pastille d'une teinte ; celle du dossier est entourée.
fn swatch(folder: &FolderView, tint: Tint, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let ring = if folder.color == tint {
        t.color.text
    } else {
        t.color.transparent
    };
    div()
        .id(SharedString::from(format!("library-color-{tint:?}")))
        .size(t.size.pill)
        .rounded_full()
        .border(t.size.border_thick)
        .border_color(ring)
        .bg(t.color.tint(tint).ink)
        .cursor_pointer()
        .on_click(
            ctx.intents
                .on_click(Intent::Library(LibraryIntent::SetColor(folder.id, tint))),
        )
}

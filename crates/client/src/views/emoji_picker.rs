//! Sélecteur d'emojis (F203), au-dessus de la zone d'écriture : sa
//! recherche, les onglets des catégories, puis la grille d'une seule
//! catégorie ou des résultats bornés de la recherche (repli de T56), dont
//! seules les lignes visibles sont dessinées ; ou le texte de la limite à
//! 5 emojis d'un message (F209). Un clic hors du sélecteur le ferme.

use std::sync::Arc;

use disvoice_client_core::app::{
    CategoryTabView, EmojiCellView, EmojiPickerView, Field, Intent, PickerContent, ReactIntent,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, uniform_list,
};

use super::Ctx;
use super::widgets::{floating_menu, keep_focus, raised};
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Sélecteur ouvert, posé au-dessus de l'élément qui le contient, à
/// droite.
pub(crate) fn render(picker: &EmojiPickerView, ctx: &Ctx, cx: &App) -> impl IntoElement {
    let t = ctx.theme;
    let intents = ctx.intents.clone();
    let body = raised(t)
        .absolute()
        .bottom_full()
        .right(t.space.x2l)
        .w(t.emoji.picker_width)
        .flex()
        .flex_col()
        .gap(t.space.sm)
        .p(t.space.md)
        .rounded(t.radius.xl)
        // Un clic dans le sélecteur hors d'un champ laisse le focus à la
        // recherche.
        .on_mouse_down(MouseButton::Left, keep_focus)
        .child(ctx.input(Field::EmojiSearch, cx))
        .child(tabs(&picker.tabs, ctx))
        .child(content(&picker.content, t, ctx))
        .on_mouse_down_out(move |_, _, _| {
            intents.send(Intent::React(ReactIntent::ClosePicker));
        });
    floating_menu(body)
}

/// Onglets : le premier emoji de chaque catégorie, son nom en infobulle.
fn tabs(list: &[CategoryTabView], ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let tabs = list.iter().map(|tab| {
        let background = if tab.selected {
            t.color.selected
        } else {
            t.color.transparent
        };
        div()
            .id(SharedString::from(format!(
                "emoji-tab-{}",
                tab.symbol.as_str()
            )))
            .flex()
            .items_center()
            .justify_center()
            .size(t.emoji.cell)
            .rounded(t.radius.md)
            .bg(background)
            .text_size(t.text.lg)
            .child(tab.symbol.as_str())
            .tooltip(Tooltip::text(tab.label.clone()))
            // Le clic laisse le focus à la recherche.
            .on_mouse_down(MouseButton::Left, keep_focus)
            // Inactif quand la limite remplace la grille (F209).
            .map(|tab_view| match tab.intent.clone() {
                Some(intent) => tab_view
                    .cursor_pointer()
                    .hover(|style| style.bg(t.color.hover))
                    .on_click(ctx.intents.on_click_here(intent)),
                None => tab_view.opacity(t.opacity.disabled),
            })
    });
    div()
        .flex()
        .justify_between()
        .border_b(t.size.border)
        .border_color(t.color.divider)
        .pb(t.space.xs)
        .children(tabs)
}

fn content(content: &PickerContent, t: &Theme, ctx: &Ctx) -> AnyElement {
    match content {
        PickerContent::Grid { key, cells } => grid(key, Arc::clone(cells), ctx),
        PickerContent::Empty(text) | PickerContent::Limit(text) => div()
            .h(t.emoji.grid_height)
            .flex()
            .items_center()
            .justify_center()
            .px(t.space.xl)
            .text_size(t.text.sm)
            .text_color(t.color.muted)
            .whitespace_normal()
            .child(SharedString::from(text.clone()))
            .into_any_element(),
    }
}

/// Grille, par lignes de `columns` cases : seules les lignes visibles
/// sont construites. Elle repart du haut quand ce qu'elle montre change.
fn grid(key: &impl std::hash::Hash, cells: Arc<[EmojiCellView]>, ctx: &Ctx) -> AnyElement {
    let t = ctx.theme;
    let columns = t.emoji.columns.max(1);
    let rows = cells.len().div_ceil(columns);
    let intents = ctx.intents.clone();
    let id = SharedString::from(format!("emoji-grid-{}", hash(key)));
    uniform_list(id, rows, move |range, _, cx| {
        let theme = crate::theme::current(cx);
        range
            .map(|row| {
                let start = row * columns;
                let end = (start + columns).min(cells.len());
                let row_cells = cells.get(start..end).unwrap_or_default();
                div().flex().children(
                    row_cells
                        .iter()
                        .map(|cell| cell_view(cell, &theme, &intents)),
                )
            })
            .collect()
    })
    .h(t.emoji.grid_height)
    .into_any_element()
}

fn cell_view(
    cell: &EmojiCellView,
    t: &Theme,
    intents: &crate::intents::Intents,
) -> impl IntoElement {
    div()
        .id(SharedString::from(format!("emoji-{}", cell.emoji.as_str())))
        .flex()
        .items_center()
        .justify_center()
        .size(t.emoji.cell)
        .rounded(t.radius.md)
        .cursor_pointer()
        .hover(|style| style.bg(t.color.hover))
        .text_size(t.emoji.glyph)
        .child(cell.emoji.as_str())
        .when_some(cell.name.clone(), |cell_view, name| {
            cell_view.tooltip(Tooltip::text(name))
        })
        .on_mouse_down(MouseButton::Left, keep_focus)
        .on_click(intents.on_click_here(cell.intent.clone()))
}

/// Empreinte de ce que montre la grille, pour son identifiant.
fn hash(key: &impl std::hash::Hash) -> u64 {
    use std::hash::{BuildHasher as _, BuildHasherDefault, DefaultHasher};
    BuildHasherDefault::<DefaultHasher>::default().hash_one(key)
}

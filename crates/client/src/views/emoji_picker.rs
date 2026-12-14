//! Emoji picker (F203), above the composer: its
//! search, the category tabs, then the grid of a single
//! category or the bounded search results (fallback of T56), of which
//! only the visible rows are drawn; or the text of the limit of
//! 5 emojis per message (F209); or the "GIF" tab (F250). A click outside
//! the picker closes it.

use std::sync::Arc;

use disvoice_client_core::app::{
    EmojiCellView, EmojiPickerView, Field, GifTabView, Intent, PickerContent, ReactIntent,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, uniform_list,
};

use super::Ctx;
use super::gif_picker;
use super::widgets::{error_text, floating_menu, keep_focus, raised};
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Open picker, laid above the element that contains it, on the
/// right.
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
        // A click in the picker outside a field leaves the focus on the
        // search.
        .on_mouse_down(MouseButton::Left, keep_focus)
        .child(ctx.input(Field::EmojiSearch, cx))
        .child(tabs(picker, ctx))
        .child(match &picker.gifs {
            Some(gifs) => gif_picker::list(&gifs.list, ctx)
                .children(error_text(gifs.error.as_ref(), t))
                .into_any_element(),
            None => content(&picker.content, t, ctx),
        })
        .on_mouse_down_out(move |_, _, _| {
            intents.send(Intent::React(ReactIntent::ClosePicker));
        });
    floating_menu(body)
}

/// Tabs: the first emoji of each category, its name in a tooltip, then
/// "GIF" where it is allowed (F250).
fn tabs(picker: &EmojiPickerView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let tabs = picker.tabs.iter().map(|tab| {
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
            // The click leaves the focus on the search.
            .on_mouse_down(MouseButton::Left, keep_focus)
            // Inactive when the limit replaces the grid (F209).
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
        .children(picker.gif_tab.as_ref().map(|tab| gif_tab(tab, ctx)))
}

/// "GIF" tab button.
fn gif_tab(tab: &GifTabView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let background = if tab.selected {
        t.color.selected
    } else {
        t.color.transparent
    };
    div()
        .id("emoji-tab-gif")
        .flex()
        .items_center()
        .justify_center()
        .h(t.emoji.cell)
        .px(t.space.xs)
        .rounded(t.radius.md)
        .bg(background)
        .text_size(t.text.sm)
        .font_weight(t.weight.semibold)
        .child(SharedString::from(tab.label.clone()))
        .cursor_pointer()
        .hover(|style| style.bg(t.color.hover))
        .on_mouse_down(MouseButton::Left, keep_focus)
        .on_click(ctx.intents.on_click_here(tab.intent.clone()))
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

/// Grid, in rows of `columns` cells: only the visible rows
/// are built. It restarts from the top when what it shows changes.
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

/// Fingerprint of what the grid shows, for its identifier.
fn hash(key: &impl std::hash::Hash) -> u64 {
    use std::hash::{BuildHasher as _, BuildHasherDefault, DefaultHasher};
    BuildHasherDefault::<DefaultHasher>::default().hash_one(key)
}

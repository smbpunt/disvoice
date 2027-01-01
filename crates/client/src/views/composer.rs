//! Composer (F30): toolbar (F195), multi-line field
//! (F197), counter out of 2,000, error, edit mode (F33),
//! "Réponse à {pseudo}" strip (F211),
//! proposed nicknames after `@` (F113) or emojis after `:` (F204),
//! results of a title to launch (F517), emoji
//! button and its picker (F203), "+" to attach files (F266), files around
//! it (F235 to F238).

use disvoice_client_core::app::{
    ActionView, ChatView, ComposerView, EntryClosedView, Field, SuggestionView, ToolbarButtonView,
};
use disvoice_client_core::i18n::ChatText;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Div, Hsla, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, svg,
};

use super::controls::tool_button;
use super::widgets::{ButtonKind, button, error_text, keep_focus, one_line, raised};
use super::{Ctx, composer_files, emoji_picker, lookup, replies};
use crate::icons;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Composer under the messages, replaced by its reason where I may not write
/// (F332, F336, F603, F605). Reacting may stay possible there: the picker opened
/// on a message is drawn all the same.
pub(crate) fn render(chat: &ChatView, ctx: &Ctx, cx: &App) -> gpui::AnyElement {
    match &chat.closed {
        Some(closed) => div()
            .relative()
            .flex_shrink_0()
            .child(closed_entry(closed, ctx))
            .children(picker(chat, ctx, cx))
            .into_any_element(),
        None => open_entry(chat, ctx, cx).into_any_element(),
    }
}

/// The emoji picker, above the composer or what replaces it.
fn picker(chat: &ChatView, ctx: &Ctx, cx: &App) -> Option<impl IntoElement> {
    let open = chat.picker.as_ref()?;
    Some(emoji_picker::render(open, ctx, cx))
}

/// Why I may not write, where the field was: « Vous ne pouvez pas écrire dans
/// ce canal. », or « Vous avez bloqué {pseudo}. » and « Débloquer »…
fn closed_entry(closed: &EntryClosedView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .items_center()
        .gap(t.space.lg)
        .mx(t.space.x2l)
        .mb(t.space.x2l)
        .px(t.space.xl)
        .py(t.space.md)
        .rounded(t.radius.lg)
        .border(t.size.border)
        .border_color(t.color.border_strong)
        .bg(t.color.field)
        .child(
            div()
                .flex_1()
                .text_color(t.color.muted)
                .child(SharedString::from(closed.text.clone())),
        )
        .children(closed.unblock.as_ref().map(|unblock| {
            let handler = ctx.intents.on_click(unblock.intent.clone());
            button(
                "composer-unblock",
                unblock.label.clone(),
                ButtonKind::Secondary,
                Some(handler),
                t,
            )
        }))
}

/// The composer itself.
fn open_entry(chat: &ChatView, ctx: &Ctx, cx: &App) -> impl IntoElement {
    let t = ctx.theme;
    let composer = &chat.composer;
    let field = if composer.enabled {
        ctx.input(Field::Composer, cx)
    } else {
        offline_field(ctx).into_any_element()
    };
    div()
        .relative()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .flex_shrink_0()
        .capture_action(composer_files::on_paste(ctx.intents.clone()))
        .px(t.space.x2l)
        .pb(t.space.x2l)
        .children(
            composer
                .lookup
                .as_ref()
                .map(|view| lookup::render(view, ctx)),
        )
        .children(suggestions(&composer.suggestions, ctx))
        .children(composer.editing.then(|| editing_hint(ctx)))
        .children(composer.reply.as_ref().map(|band| replies::band(band, ctx)))
        .children(composer_files::render(&composer.files, ctx))
        .children(tools(composer, ctx, cx))
        .child(field)
        .child(footer(composer, ctx))
        .children(picker(chat, ctx, cx))
}

/// Reminder of edit mode (F33).
fn editing_hint(ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .text_size(t.text.xs)
        .font_weight(t.weight.medium)
        .text_color(t.color.accent_text)
        .child(ChatText::EditingHint.text(ctx.lang))
}

/// Under the field: the error on the left, the counter out of 2,000 on the right.
fn footer(composer: &ComposerView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let counter_color = if composer.over_limit {
        t.color.alert_text
    } else {
        t.color.muted
    };
    div()
        .flex()
        .justify_between()
        .child(div().children(error_text(composer.error.as_ref(), t)))
        .child(
            div()
                .text_size(t.text.xs)
                .text_color(counter_color)
                .child(SharedString::from(composer.counter.clone())),
        )
}

/// Formatting toolbar on the left, "+" (F266) and the emoji button (its
/// picker holds the "GIF" tab) on the right, above the field; they stay
/// in a channel without formatting (F200).
fn tools(composer: &ComposerView, ctx: &Ctx, cx: &App) -> Option<Div> {
    let toolbar = toolbar(&composer.toolbar, ctx, cx);
    let attach = composer
        .files
        .attach
        .as_ref()
        .map(|label| composer_files::attach_button(label, ctx));
    let emoji = composer
        .emoji
        .as_ref()
        .map(|emoji| emoji_button(emoji, ctx));
    if toolbar.is_none() && attach.is_none() && emoji.is_none() {
        return None;
    }
    Some(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(div().children(toolbar))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(ctx.theme.space.xs)
                    .children(attach)
                    .children(emoji),
            ),
    )
}

/// Emoji button: opens the picker (a second click does not close it, the
/// click outside the picker having already closed it).
fn emoji_button(emoji: &ActionView, ctx: &Ctx) -> impl IntoElement {
    tool_button("composer-emoji", icons::SMILE, &emoji.label, ctx.theme)
        .on_click(ctx.intents.on_click_here(emoji.intent.clone()))
}

/// Toolbar above the field (F195); nothing in a channel without
/// formatting (F200). A button passes its action to the field, which
/// signals it with its selection; the field keeps the focus.
fn toolbar(items: &[ToolbarButtonView], ctx: &Ctx, cx: &App) -> Option<Div> {
    let t = ctx.theme;
    let input = ctx
        .inputs
        .iter()
        .find(|input| input.read(cx).field() == Field::Composer)?;
    if items.is_empty() {
        return None;
    }
    let buttons = items.iter().map(|item| {
        let (input, button) = (input.clone(), item.button);
        div()
            .id(SharedString::from(format!("format-{button:?}")))
            .p(t.space.xs)
            .rounded(t.radius.md)
            .cursor_pointer()
            .hover(|style| style.bg(t.color.hover))
            .child(
                svg()
                    .path(icons::format(button))
                    .size(t.size.icon_sm)
                    .text_color(t.color.secondary),
            )
            .tooltip(Tooltip::text(item.label.clone()))
            // The click does not take the focus from the field.
            .on_mouse_down(MouseButton::Left, keep_focus)
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                input.update(cx, |input, cx| input.format(button, cx));
            })
    });
    Some(div().flex().gap(t.space.xs).children(buttons))
}

/// Inactive field, offline server.
fn offline_field(ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .px(t.space.xl)
        .py(t.space.md)
        .rounded(t.radius.lg)
        .border(t.size.border)
        .border_color(t.color.border_strong)
        .bg(t.color.field)
        .text_color(t.color.muted)
        .child(ChatText::Offline.text(ctx.lang))
}

/// Background, text and hover background of a proposed nickname: the chosen row
/// keeps its accent background on hover, otherwise its white text
/// would disappear.
pub(crate) fn suggestion_colors(selected: bool, t: &Theme) -> (Hsla, Hsla, Option<Hsla>) {
    if selected {
        (t.color.accent, t.color.on_accent, None)
    } else {
        (t.color.transparent, t.color.text, Some(t.color.hover))
    }
}

/// List of proposed nicknames, or of commands with what they do (F529), above
/// the field: the one chosen with the arrows in accent, a click picks one (F113). Nothing when it is closed.
fn suggestions(list: &[SuggestionView], ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    if list.is_empty() {
        return None;
    }
    let items = list.iter().enumerate().map(|(index, item)| {
        let (background, text, hover) = suggestion_colors(item.selected, t);
        div()
            .id(SharedString::from(format!("suggestion-{index}")))
            .px(t.space.md)
            .py(t.space.xs)
            .rounded(t.radius.md)
            .text_size(t.text.sm)
            .cursor_pointer()
            .text_color(text)
            .bg(background)
            .when_some(hover, |row, hover| row.hover(move |style| style.bg(hover)))
            .flex()
            .gap(t.space.md)
            .child(SharedString::from(item.label.clone()))
            .children(
                item.help
                    .clone()
                    .map(|help| one_line(help).opacity(t.opacity.hover)),
            )
            .on_click(ctx.intents.on_click_here(item.intent.clone()))
    });
    Some(
        raised(t)
            .flex()
            .flex_col()
            .p(t.space.xs)
            .rounded(t.radius.xl)
            .children(items),
    )
}

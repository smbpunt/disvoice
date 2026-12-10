//! Zone d'écriture (F30) : barre d'outils (F195), champ à plusieurs
//! lignes (F197), compteur sur 2 000, erreur, mode modification (F33),
//! bande « Réponse à {pseudo} » (F211),
//! pseudos proposés après `@` (F113) ou emojis après `:` (F204), bouton
//! emoji et son sélecteur (F203).

use disvoice_client_core::app::{
    ActionView, ChatView, ComposerView, Field, SuggestionView, ToolbarButtonView,
};
use disvoice_client_core::i18n::ChatText;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Div, Hsla, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, svg,
};

use super::widgets::{error_text, keep_focus, raised};
use super::{Ctx, emoji_picker, replies};
use crate::icons;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Zone d'écriture sous les messages.
pub(crate) fn render(chat: &ChatView, ctx: &Ctx, cx: &App) -> impl IntoElement {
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
        .px(t.space.x2l)
        .pb(t.space.x2l)
        .children(suggestions(&composer.suggestions, ctx))
        .children(composer.editing.then(|| editing_hint(ctx)))
        .children(composer.reply.as_ref().map(|band| replies::band(band, ctx)))
        .children(tools(composer, ctx, cx))
        .child(field)
        .child(footer(composer, ctx))
        .children(
            chat.picker
                .as_ref()
                .map(|picker| emoji_picker::render(picker, ctx, cx)),
        )
}

/// Rappel du mode modification (F33).
fn editing_hint(ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .text_size(t.text.xs)
        .font_weight(t.weight.medium)
        .text_color(t.color.accent_text)
        .child(ChatText::EditingHint.text(ctx.lang))
}

/// Sous le champ : l'erreur à gauche, le compteur sur 2 000 à droite.
fn footer(composer: &ComposerView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let counter_color = if composer.over_limit {
        t.color.danger_text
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

/// Barre d'outils de mise en forme et bouton emoji, au-dessus du champ ;
/// le bouton emoji reste dans un canal sans mise en forme (F200).
fn tools(composer: &ComposerView, ctx: &Ctx, cx: &App) -> Option<Div> {
    let toolbar = toolbar(&composer.toolbar, ctx, cx);
    let emoji = composer
        .emoji
        .as_ref()
        .map(|emoji| emoji_button(emoji, ctx));
    if toolbar.is_none() && emoji.is_none() {
        return None;
    }
    Some(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(div().children(toolbar))
            .children(emoji),
    )
}

/// Bouton emoji : ouvre le sélecteur (un second clic ne le ferme pas, le
/// clic hors du sélecteur l'ayant déjà fermé).
fn emoji_button(emoji: &ActionView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    div()
        .id("composer-emoji")
        .p(t.space.xs)
        .rounded(t.radius.md)
        .cursor_pointer()
        .hover(|style| style.bg(t.color.hover))
        .child(
            svg()
                .path(icons::SMILE)
                .size(t.size.icon_sm)
                .text_color(t.color.secondary),
        )
        .tooltip(Tooltip::text(emoji.label.clone()))
        .on_click(ctx.intents.on_click_here(emoji.intent.clone()))
}

/// Barre d'outils au-dessus du champ (F195) ; rien dans un canal sans
/// mise en forme (F200). Un bouton transmet son action au champ, qui la
/// signale avec sa sélection ; le champ garde le focus.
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
            // Le clic ne prend pas le focus au champ.
            .on_mouse_down(MouseButton::Left, keep_focus)
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                input.update(cx, |input, cx| input.format(button, cx));
            })
    });
    Some(div().flex().gap(t.space.xs).children(buttons))
}

/// Champ inactif, serveur hors ligne.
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

/// Fond, texte et fond au survol d'un pseudo proposé : la ligne choisie
/// garde son fond d'accent au survol, sans quoi son texte blanc
/// disparaîtrait.
pub(crate) fn suggestion_colors(selected: bool, t: &Theme) -> (Hsla, Hsla, Option<Hsla>) {
    if selected {
        (t.color.accent, t.color.on_accent, None)
    } else {
        (t.color.transparent, t.color.text, Some(t.color.hover))
    }
}

/// Liste des pseudos proposés, au-dessus du champ : le choisi aux flèches
/// en accent, un clic en choisit un (F113). Rien quand elle est fermée.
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
            .child(SharedString::from(item.label.clone()))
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

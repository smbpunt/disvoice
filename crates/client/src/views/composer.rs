//! Zone d'écriture (F30) : champ, compteur sur 2 000, erreur, mode
//! modification (F33), pseudos proposés après `@` (F113).

use disvoice_client_core::app::{ChatView, Field, SuggestionView};
use gpui::{
    App, Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, rgb,
};

use super::Ctx;
use super::widgets::error_text;
use crate::theme;

/// Zone d'écriture sous les messages.
pub(crate) fn render(chat: &ChatView, ctx: &Ctx, cx: &App) -> impl IntoElement {
    let composer = &chat.composer;
    let counter_color = if composer.over_limit {
        theme::DANGER
    } else {
        theme::MUTED
    };
    let field = if composer.enabled {
        ctx.input(Field::Composer, cx)
    } else {
        div()
            .px_3()
            .py_2()
            .rounded_md()
            .bg(rgb(theme::INPUT_BG))
            .text_color(rgb(theme::MUTED))
            .child("Pas connecté : écriture impossible pour l'instant")
            .into_any_element()
    };
    div()
        .flex()
        .flex_col()
        .gap_1()
        .flex_shrink_0()
        .px_4()
        .pb_4()
        .children(suggestions(&composer.suggestions, ctx))
        .children(composer.editing.then(|| {
            div()
                .text_xs()
                .text_color(rgb(theme::ACCENT))
                .child("Modification d'un message — Entrée pour enregistrer, Échap pour annuler")
        }))
        .child(field)
        .child(
            div()
                .flex()
                .justify_between()
                .child(div().children(error_text(composer.error.as_ref())))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(counter_color))
                        .child(SharedString::from(composer.counter.clone())),
                ),
        )
}

/// Liste des pseudos proposés, au-dessus du champ : le choisi aux flèches
/// en accent, un clic en choisit un (F113). Rien quand elle est fermée.
fn suggestions(list: &[SuggestionView], ctx: &Ctx) -> Option<Div> {
    if list.is_empty() {
        return None;
    }
    let items = list.iter().enumerate().map(|(index, item)| {
        let background = if item.selected {
            theme::ACCENT
        } else {
            theme::INPUT_BG
        };
        div()
            .id(SharedString::from(format!("suggestion-{index}")))
            .px_2()
            .py_1()
            .rounded_md()
            .text_sm()
            .cursor_pointer()
            .text_color(rgb(theme::TEXT))
            .bg(rgb(background))
            .hover(|style| style.bg(rgb(theme::HOVER_BG)))
            .child(SharedString::from(item.label.clone()))
            .on_click(ctx.intents.on_click_here(item.intent.clone()))
    });
    Some(
        div()
            .flex()
            .flex_col()
            .p_1()
            .rounded_md()
            .bg(rgb(theme::SERVERS_BG))
            .children(items),
    )
}

//! Onglet « Apparence » des réglages (F161, F186) : « Thème » et « Langue »,
//! chacun en une rangée de choix exclusifs. Les textes et les choix
//! viennent de la vue ; le client reste sombre tant que le thème n'est pas
//! appliqué (T47).

use disvoice_client_core::app::{AppearanceOption, AppearanceView};
use gpui::{Div, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::controls::chip;
use super::settings::section;
use super::widgets::caption;

/// Contenu de l'onglet.
pub(crate) fn render(view: &AppearanceView, ctx: &Ctx) -> Div {
    section(&view.title)
        .child(choices(&view.theme_title, "theme", &view.themes, ctx))
        .child(choices(
            &view.language_title,
            "language",
            &view.languages,
            ctx,
        ))
}

/// Rangée de choix exclusifs, sous un titre.
fn choices(title: &str, id: &str, options: &[AppearanceOption], ctx: &Ctx) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(caption(title.to_uppercase()))
        .child(
            div()
                .flex()
                .gap_2()
                .children(options.iter().enumerate().map(|(index, option)| {
                    chip(
                        SharedString::from(format!("{id}-{index}")),
                        option.label.clone(),
                        option.selected,
                        Some(ctx.intents.on_click(option.intent.clone())),
                    )
                })),
        )
}

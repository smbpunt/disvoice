//! Onglet « Apparence » des réglages (F161, F186) : « Thème » et « Langue »,
//! chacun en une rangée de choix exclusifs, puis la case « Me prévenir
//! quand on répond à mes messages » (F216). Les textes et les choix
//! viennent de la vue ; le thème choisi s'applique à toutes les fenêtres
//! dès le clic (T47).

use disvoice_client_core::app::{AppearanceOption, AppearanceView};
use gpui::{Div, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::controls::{chip, toggle};
use super::settings::section;
use super::widgets::section_label;

/// Contenu de l'onglet.
pub(crate) fn render(view: &AppearanceView, ctx: &Ctx) -> Div {
    section(&view.title, ctx)
        .child(choices(&view.theme_title, "theme", &view.themes, ctx))
        .child(choices(
            &view.language_title,
            "language",
            &view.languages,
            ctx,
        ))
        .child(toggle(
            "reply-notice",
            &view.reply_notice.label,
            view.reply_notice.on,
            view.reply_notice.intent.clone(),
            ctx,
        ))
}

/// Rangée de choix exclusifs, sous un titre.
fn choices(title: &str, id: &str, options: &[AppearanceOption], ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.sm)
        .child(section_label(title, t))
        .child(
            div()
                .flex()
                .gap(t.space.md)
                .children(options.iter().enumerate().map(|(index, option)| {
                    chip(
                        SharedString::from(format!("{id}-{index}")),
                        option.label.clone(),
                        option.selected,
                        Some(ctx.intents.on_click(option.intent.clone())),
                        t,
                    )
                })),
        )
}

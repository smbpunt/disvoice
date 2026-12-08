//! Onglet « Identité » des réglages : export et import (F03, F63), avec
//! sélecteur de fichier natif ; et saisie du jeton admin du premier
//! démarrage (F42).

use std::path::PathBuf;

use disvoice_client_core::app::{Field, IdentityView, Intent, SettingsTab, TokenView};
use disvoice_client_core::i18n::{CommonLabel, IdentityLabel, IdentityText};
use gpui::{
    App, ClickEvent, Div, ParentElement as _, PathPromptOptions, SharedString, Styled as _, Window,
    div,
};

use super::Ctx;
use super::modals::{buttons, card, labeled, paragraph};
use super::settings::section;
use super::widgets::{ButtonKind, button, caption};
use crate::intents::Intents;

/// Explication en langage simple (F63) : à quoi sert le fichier, ce qu'on
/// perd sans lui, où le garder.
const EXPLANATIONS: [(IdentityLabel, IdentityLabel); 3] = [
    (IdentityLabel::PurposeTitle, IdentityLabel::Purpose),
    (IdentityLabel::LossTitle, IdentityLabel::Loss),
    (IdentityLabel::KeepTitle, IdentityLabel::Keep),
];

/// Onglet « Identité » de la page de réglages.
pub(crate) fn render(identity: &IdentityView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let idle = !identity.busy && identity.confirm.is_none();
    let base = section(SettingsTab::Identity.text(ctx.lang), ctx)
        .children(EXPLANATIONS.iter().map(|(title, text)| {
            div()
                .flex()
                .flex_col()
                .gap(t.space.xs)
                .child(
                    caption(title.text(ctx.lang).to_uppercase(), t).font_weight(t.weight.semibold),
                )
                .child(paragraph(text.text(ctx.lang), t))
        }))
        .child(
            caption(
                IdentityText::PublicKey(identity.public_key.clone()).text(ctx.lang),
                t,
            )
            .whitespace_normal(),
        )
        .child(labeled(
            IdentityLabel::Path.text(ctx.lang),
            ctx.input(Field::IdentityPath, cx),
            identity.error.as_ref(),
            t,
        ))
        .children(identity.message.as_ref().map(|message| {
            div()
                .text_size(t.text.sm)
                .text_color(t.color.online_text)
                .child(SharedString::from(message.clone()))
        }));
    match &identity.confirm {
        Some(warning) => base.child(confirm(warning, ctx)),
        None => base.child(actions(idle, ctx)),
    }
}

fn actions(idle: bool, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let when_idle = |intent| idle.then(|| ctx.intents.on_click(intent));
    buttons(t)
        .flex_wrap()
        .child(button(
            "pick-export",
            IdentityLabel::PickExport.text(ctx.lang),
            ButtonKind::Secondary,
            idle.then(|| pick_new(ctx.intents.clone())),
            t,
        ))
        .child(button(
            "pick-import",
            IdentityLabel::PickImport.text(ctx.lang),
            ButtonKind::Secondary,
            idle.then(|| pick_existing(ctx.intents.clone())),
            t,
        ))
        .child(button(
            "export-identity",
            IdentityLabel::Export.text(ctx.lang),
            ButtonKind::Primary,
            when_idle(Intent::ExportIdentity),
            t,
        ))
        .child(button(
            "import-identity",
            IdentityLabel::Import.text(ctx.lang),
            ButtonKind::Danger,
            when_idle(Intent::ImportIdentity),
            t,
        ))
}

fn confirm(warning: &str, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .child(
            div()
                .text_size(t.text.sm)
                .whitespace_normal()
                .text_color(t.color.pending_ink)
                .child(SharedString::from(warning.to_owned())),
        )
        .child(
            buttons(t)
                .child(button(
                    "cancel-import",
                    CommonLabel::Cancel.text(ctx.lang),
                    ButtonKind::Secondary,
                    Some(ctx.intents.on_click(Intent::Cancel)),
                    t,
                ))
                .child(button(
                    "confirm-import",
                    IdentityLabel::Replace.text(ctx.lang),
                    ButtonKind::Danger,
                    Some(ctx.intents.on_click(Intent::ConfirmImport)),
                    t,
                )),
        )
}

/// Sélecteur natif d'un nouveau fichier (export).
fn pick_new(intents: Intents) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, _, cx| {
        let directory = dirs_home();
        let answer = cx.prompt_for_new_path(&directory, Some("identite-disvoice.json"));
        let intents = intents.clone();
        cx.spawn(async move |_| {
            if let Ok(Ok(Some(path))) = answer.await {
                intents.send(Intent::PathChosen(path));
            }
        })
        .detach();
    }
}

/// Sélecteur natif d'un fichier existant (import).
fn pick_existing(intents: Intents) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, _, cx| {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        let intents = intents.clone();
        cx.spawn(async move |_| {
            if let Ok(Ok(Some(paths))) = answer.await
                && let Some(path) = paths.into_iter().next()
            {
                intents.send(Intent::PathChosen(path));
            }
        })
        .detach();
    }
}

fn dirs_home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

/// Carte du jeton admin.
pub(crate) fn token(token: &TokenView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let send = (!token.busy).then(|| ctx.intents.on_click(Intent::RedeemToken));
    card(IdentityLabel::BecomeAdmin.text(ctx.lang), t)
        .child(paragraph(IdentityLabel::TokenHelp.text(ctx.lang), t))
        .child(labeled(
            IdentityLabel::TokenField.text(ctx.lang),
            ctx.input(Field::AdminToken, cx),
            token.error.as_ref(),
            t,
        ))
        .child(
            buttons(t)
                .child(button(
                    "cancel-token",
                    CommonLabel::Cancel.text(ctx.lang),
                    ButtonKind::Secondary,
                    Some(ctx.intents.on_click(Intent::Cancel)),
                    t,
                ))
                .child(button(
                    "send-token",
                    CommonLabel::Validate.text(ctx.lang),
                    ButtonKind::Primary,
                    send,
                    t,
                )),
        )
}

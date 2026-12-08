//! Onglet « Identité » des réglages : export et import (F03, F63), avec
//! sélecteur de fichier natif ; et saisie du jeton admin du premier
//! démarrage (F42).

use std::path::PathBuf;

use disvoice_client_core::app::{Field, IdentityView, Intent, SettingsTab, TokenView};
use disvoice_client_core::i18n::{CommonLabel, IdentityLabel, IdentityText};
use gpui::{
    App, ClickEvent, Div, ParentElement as _, PathPromptOptions, SharedString, Styled as _, Window,
    div, rgb,
};

use super::Ctx;
use super::modals::{buttons, card, labeled};
use super::settings::section;
use super::widgets::{ButtonKind, button, caption};
use crate::intents::Intents;
use crate::theme;

/// Explication en langage simple (F63) : à quoi sert le fichier, ce qu'on
/// perd sans lui, où le garder.
const EXPLANATIONS: [(IdentityLabel, IdentityLabel); 3] = [
    (IdentityLabel::PurposeTitle, IdentityLabel::Purpose),
    (IdentityLabel::LossTitle, IdentityLabel::Loss),
    (IdentityLabel::KeepTitle, IdentityLabel::Keep),
];

/// Onglet « Identité » de la page de réglages.
pub(crate) fn render(identity: &IdentityView, ctx: &Ctx, cx: &App) -> Div {
    let idle = !identity.busy && identity.confirm.is_none();
    let base = section(SettingsTab::Identity.text(ctx.lang))
        .children(EXPLANATIONS.iter().map(|(title, text)| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(caption(title.text(ctx.lang).to_uppercase()))
                .child(
                    div()
                        .text_sm()
                        .whitespace_normal()
                        .child(text.text(ctx.lang)),
                )
        }))
        .child(
            caption(IdentityText::PublicKey(identity.public_key.clone()).text(ctx.lang))
                .whitespace_normal(),
        )
        .child(labeled(
            IdentityLabel::Path.text(ctx.lang),
            ctx.input(Field::IdentityPath, cx),
            identity.error.as_ref(),
        ))
        .children(identity.message.as_ref().map(|message| {
            div()
                .text_sm()
                .text_color(rgb(theme::ONLINE))
                .child(SharedString::from(message.clone()))
        }));
    match &identity.confirm {
        Some(warning) => base.child(confirm(warning, ctx)),
        None => base.child(actions(idle, ctx)),
    }
}

fn actions(idle: bool, ctx: &Ctx) -> Div {
    let when_idle = |intent| idle.then(|| ctx.intents.on_click(intent));
    buttons()
        .flex_wrap()
        .child(button(
            "pick-export",
            IdentityLabel::PickExport.text(ctx.lang),
            ButtonKind::Secondary,
            idle.then(|| pick_new(ctx.intents.clone())),
        ))
        .child(button(
            "pick-import",
            IdentityLabel::PickImport.text(ctx.lang),
            ButtonKind::Secondary,
            idle.then(|| pick_existing(ctx.intents.clone())),
        ))
        .child(button(
            "export-identity",
            IdentityLabel::Export.text(ctx.lang),
            ButtonKind::Primary,
            when_idle(Intent::ExportIdentity),
        ))
        .child(button(
            "import-identity",
            IdentityLabel::Import.text(ctx.lang),
            ButtonKind::Danger,
            when_idle(Intent::ImportIdentity),
        ))
}

fn confirm(warning: &str, ctx: &Ctx) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_sm()
                .whitespace_normal()
                .text_color(rgb(theme::PENDING))
                .child(SharedString::from(warning.to_owned())),
        )
        .child(
            buttons()
                .child(button(
                    "cancel-import",
                    CommonLabel::Cancel.text(ctx.lang),
                    ButtonKind::Secondary,
                    Some(ctx.intents.on_click(Intent::Cancel)),
                ))
                .child(button(
                    "confirm-import",
                    IdentityLabel::Replace.text(ctx.lang),
                    ButtonKind::Danger,
                    Some(ctx.intents.on_click(Intent::ConfirmImport)),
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
    let send = (!token.busy).then(|| ctx.intents.on_click(Intent::RedeemToken));
    card(IdentityLabel::BecomeAdmin.text(ctx.lang))
        .child(
            div()
                .text_sm()
                .whitespace_normal()
                .child(IdentityLabel::TokenHelp.text(ctx.lang)),
        )
        .child(labeled(
            IdentityLabel::TokenField.text(ctx.lang),
            ctx.input(Field::AdminToken, cx),
            token.error.as_ref(),
        ))
        .child(
            buttons()
                .child(button(
                    "cancel-token",
                    CommonLabel::Cancel.text(ctx.lang),
                    ButtonKind::Secondary,
                    Some(ctx.intents.on_click(Intent::Cancel)),
                ))
                .child(button(
                    "send-token",
                    CommonLabel::Validate.text(ctx.lang),
                    ButtonKind::Primary,
                    send,
                )),
        )
}

//! Identity part of the "Profile" tab: export and import (F03, F63), with
//! native file picker; and entry of the admin token of the first
//! launch (F42).

use std::path::PathBuf;

use disvoice_client_core::app::{Field, IdentityView, Intent, TokenView};
use disvoice_client_core::i18n::{CommonLabel, IdentityLabel, IdentityText, ProfileLabel};
use gpui::{
    App, ClickEvent, Div, ParentElement as _, PathPromptOptions, SharedString, Styled as _, Window,
    div,
};

use super::super::Ctx;
use super::super::modals::{buttons, card, labeled, paragraph};
use super::super::widgets::{ButtonKind, button, caption, section_label};
use crate::intents::Intents;

/// Plain-language explanation (F63): what the file is for, what is
/// lost without it, where to keep it.
const EXPLANATIONS: [(IdentityLabel, IdentityLabel); 3] = [
    (IdentityLabel::PurposeTitle, IdentityLabel::Purpose),
    (IdentityLabel::LossTitle, IdentityLabel::Loss),
    (IdentityLabel::KeepTitle, IdentityLabel::Keep),
];

/// Identity part of the "Profile" tab.
pub(super) fn render(identity: &IdentityView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let idle = !identity.busy && identity.confirm.is_none();
    let base = div()
        .flex()
        .flex_col()
        .gap(t.space.lg)
        .child(section_label(ProfileLabel::Identity.text(ctx.lang), t))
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

/// Native picker of a new file (export).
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

/// Native picker of an existing file (import).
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

/// Admin token card.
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

//! Panneau en bas de la colonne des canaux : canal vocal actif et état de
//! la liaison (F07), raccrocher, micro et casque (F21), réglages, identité,
//! jeton admin (F42) ou menu d'administration (F40) selon le rôle, et
//! journaux du client.

use std::path::PathBuf;

use disvoice_client_core::app::{
    AdminIntent, AppView, ControlsView, Intent, RoleEntry, ServerView, VoiceBarView, VoiceLinkView,
};
use gpui::{
    App, ClickEvent, Div, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div,
    rgb,
};

use super::Ctx;
use super::controls::{chip, danger_chip};
use super::widgets::caption;
use crate::theme;
use crate::tooltip::Tooltip;
use gpui::StatefulInteractiveElement as _;

/// Panneau complet.
pub(crate) fn render(server: &ServerView, view: &AppView, ctx: &Ctx) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .px_3()
        .py_2()
        .bg(rgb(theme::SERVERS_BG))
        .children(view.voice.as_ref().map(|voice| voice_bar(voice, ctx)))
        .child(identity_row(server, &view.controls, ctx))
        .child(menu_row(server, ctx))
}

/// Canal vocal actif, sur n'importe quel serveur (F07).
fn voice_bar(voice: &VoiceBarView, ctx: &Ctx) -> Div {
    let color = match voice.link {
        VoiceLinkView::Connected => theme::ONLINE,
        VoiceLinkView::Connecting | VoiceLinkView::Reconnecting => theme::PENDING,
        VoiceLinkView::Unreachable => theme::DANGER,
    };
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(color))
                        .child(SharedString::from(voice.status.clone())),
                )
                .child(caption(voice.place.clone()).truncate()),
        )
        .child(danger_chip(
            "hang-up",
            "Raccrocher",
            ctx.intents.on_click(Intent::LeaveVoice),
        ))
}

/// Pseudo et rôle, boutons micro et casque (F21).
fn identity_row(server: &ServerView, controls: &ControlsView, ctx: &Ctx) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(theme::TEXT))
                        .truncate()
                        .child(SharedString::from(server.me.clone())),
                )
                .child(caption(server.role.clone())),
        )
        .child(
            div()
                .flex()
                .gap_1()
                .child(mute_chip(
                    "mic",
                    "Micro",
                    controls.mic_muted,
                    &controls.mic_hint,
                    Intent::ToggleMic,
                    ctx,
                ))
                .child(mute_chip(
                    "deafen",
                    "Casque",
                    controls.deafened,
                    &controls.deafen_hint,
                    Intent::ToggleDeafen,
                    ctx,
                )),
        )
}

/// Bouton micro ou casque : rouge quand il est coupé.
fn mute_chip(
    id: &'static str,
    label: &'static str,
    muted: bool,
    hint: &str,
    intent: Intent,
    ctx: &Ctx,
) -> impl IntoElement {
    let button = if muted {
        danger_chip(id, label, ctx.intents.on_click(intent))
    } else {
        chip(id, label, false, Some(ctx.intents.on_click(intent)))
    };
    button.tooltip(Tooltip::text(hint.to_owned()))
}

/// Réglages, identité, selon le rôle administration ou jeton admin, et
/// journaux.
fn menu_row(server: &ServerView, ctx: &Ctx) -> Div {
    let role_entry = match server.role_entry {
        RoleEntry::Administration => chip(
            "admin-menu",
            "Administration",
            true,
            Some(ctx.intents.on_click(Intent::Admin(AdminIntent::Open))),
        ),
        RoleEntry::AdminToken => chip(
            "admin-token",
            "Jeton admin",
            false,
            Some(ctx.intents.on_click(Intent::OpenAdminToken)),
        ),
    };
    div()
        .flex()
        .flex_wrap()
        .gap_1()
        .child(chip(
            "settings",
            "Réglages audio",
            false,
            Some(ctx.intents.on_click(Intent::OpenSettings)),
        ))
        .child(chip(
            "identity",
            "Identité",
            false,
            Some(ctx.intents.on_click(Intent::OpenIdentity)),
        ))
        .child(role_entry)
        .child(chip(
            "logs",
            "Logs",
            false,
            Some(open_with_system(ctx.log_file.to_path_buf())),
        ))
}

/// Ouvre `path` avec l'application par défaut du système.
fn open_with_system(path: PathBuf) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, _, cx| cx.open_with_system(&path)
}

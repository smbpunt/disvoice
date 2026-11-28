//! Panneau en bas de la colonne des canaux : canal vocal actif et état de
//! la liaison (F07), raccrocher, micro et casque (F21), et l'engrenage de
//! la page de réglages (F61).

use disvoice_client_core::app::{
    AppView, ControlsView, Intent, ServerView, VoiceBarView, VoiceLinkView,
};
use gpui::{Div, IntoElement, ParentElement as _, SharedString, Styled as _, div, rgb};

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
                ))
                .child(settings_gear(ctx)),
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

/// Engrenage : ouvre la page de réglages (F61).
fn settings_gear(ctx: &Ctx) -> impl IntoElement {
    chip(
        "settings",
        "\u{2699}",
        false,
        Some(ctx.intents.on_click(Intent::OpenSettings)),
    )
    .tooltip(Tooltip::text("Réglages"))
}

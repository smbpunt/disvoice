//! Réglages audio (F20, F22, F23), sons d'interface (F60) et fiche d'un
//! utilisateur (F24).

use disvoice_client_core::app::{DeviceOption, DevicesView, Intent, SettingsView, UserCardView};
use gpui::{Div, ParentElement as _, SharedString, Styled as _, div, rgb};

use super::Ctx;
use super::controls::{chip, meter, slider, toggle};
use super::modals::{buttons, card};
use super::widgets::{ButtonKind, button, caption, error_text};
use crate::theme;

/// Carte des réglages audio.
pub(crate) fn render(settings: &SettingsView, ctx: &Ctx) -> Div {
    let level_hint = match settings.level {
        Some(_) => "Parlez : la barre passe au vert au-dessus du seuil (trait blanc).",
        None => "Niveau du micro indisponible (chaîne audio arrêtée).",
    };
    card("Réglages audio")
        .w(gpui::px(560.))
        .child(devices(&settings.devices, ctx))
        .child(slider(&settings.threshold, "threshold", ctx))
        .child(meter(settings.level.as_ref(), settings.threshold.permille))
        .child(caption(level_hint))
        .child(slider(&settings.gain, "gain", ctx))
        .child(toggle(
            "noise",
            "Réduction de bruit",
            settings.noise_suppression,
            Intent::ToggleNoiseSuppression,
            ctx,
        ))
        .child(toggle(
            "echo",
            "Annulation d'écho",
            settings.echo_cancellation,
            Intent::ToggleEchoCancellation,
            ctx,
        ))
        .child(toggle(
            "cues",
            "Sons d'interface",
            settings.cues,
            Intent::ToggleCues,
            ctx,
        ))
        .child(slider(&settings.cue_volume, "cue-volume", ctx))
        .child(buttons().child(button(
            "close-settings",
            "Fermer",
            ButtonKind::Primary,
            Some(ctx.intents.on_click(Intent::Cancel)),
        )))
}

fn devices(devices: &DevicesView, ctx: &Ctx) -> Div {
    match devices {
        DevicesView::Loading => div().child(caption("Recherche des périphériques…")),
        DevicesView::Failed(error) => div().children(error_text(Some(error))),
        DevicesView::Ready { inputs, outputs } => div()
            .flex()
            .gap_4()
            .child(device_list(
                "Micro",
                "input",
                inputs,
                Intent::SelectInput,
                ctx,
            ))
            .child(device_list(
                "Sortie",
                "output",
                outputs,
                Intent::SelectOutput,
                ctx,
            )),
    }
}

fn device_list(
    title: &str,
    id: &str,
    options: &[DeviceOption],
    intent: fn(disvoice_client_core::DeviceChoice) -> Intent,
    ctx: &Ctx,
) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap_1()
        .child(caption(title.to_uppercase()))
        .children(options.iter().enumerate().map(|(index, option)| {
            chip(
                SharedString::from(format!("{id}-{index}")),
                option.name.clone(),
                option.selected,
                Some(ctx.intents.on_click(intent(option.choice.clone()))),
            )
            .truncate()
        }))
}

/// Fiche d'un utilisateur : volume local (F24).
pub(crate) fn user_card(user: &UserCardView, ctx: &Ctx) -> Div {
    let body = match &user.volume {
        Some(volume) => slider(volume, "user-volume", ctx),
        None => div()
            .text_sm()
            .text_color(rgb(theme::MUTED))
            .child("C'est vous : le volume des autres se règle sur leur fiche."),
    };
    card(&user.nickname)
        .child(body)
        .child(buttons().child(button(
            "close-user",
            "Fermer",
            ButtonKind::Primary,
            Some(ctx.intents.on_click(Intent::Cancel)),
        )))
}

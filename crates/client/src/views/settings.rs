//! Page de réglages en plein écran, onglets à gauche (F61) : audio et micro
//! (F20, F22, F23, F60, F62), identité (F63), journaux (F64) ; et fiche
//! d'un utilisateur (F24).

use disvoice_client_core::app::{
    AudioView, DeviceOption, DevicesView, Intent, SettingsTab, SettingsView, UserCardView,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement as _, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, px, rgb,
};

use super::controls::{chip, meter, slider, toggle};
use super::modals::{buttons, card};
use super::widgets::{ButtonKind, button, caption, error_text};
use super::{Ctx, identity, logs};
use crate::theme;

/// Page complète, par-dessus toute la fenêtre.
pub(crate) fn page(settings: &SettingsView, ctx: &Ctx, cx: &App) -> AnyElement {
    let content = match settings {
        SettingsView::Audio(audio) => audio_tab(audio, ctx),
        SettingsView::Identity(view) => identity::render(view, ctx, cx),
        SettingsView::Logs(view) => logs::render(view, ctx),
    };
    div()
        .id("settings-page")
        .absolute()
        .inset_0()
        .flex()
        .bg(rgb(theme::CHAT_BG))
        .text_color(rgb(theme::TEXT))
        .occlude()
        .child(tabs(settings.tab(), ctx))
        .child(
            // Colonne flex, et non bloc : un conteneur bloc mesure ses enfants
            // sous une hauteur « min-content », où le texte n'est pas replié et
            // la rangée de boutons l'est entièrement. `flex_none` empêche le
            // contenu de rétrécir quand il dépasse : on fait défiler.
            div()
                .id("settings-content")
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_y_scroll()
                .px_8()
                .py_6()
                .child(content.flex_none().max_w(px(760.))),
        )
        .into_any_element()
}

/// Colonne des onglets, et le bouton de fermeture.
fn tabs(current: SettingsTab, ctx: &Ctx) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .w(px(220.))
        .h_full()
        .flex_shrink_0()
        .p_4()
        .bg(rgb(theme::CHANNELS_BG))
        .child(caption("RÉGLAGES").px_2().mb_1())
        .children(SettingsTab::ALL.into_iter().map(|tab| {
            div()
                .id(SharedString::from(format!("settings-tab-{tab:?}")))
                .px_2()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .text_color(rgb(if tab == current {
                    theme::TEXT
                } else {
                    theme::MUTED
                }))
                .when(tab == current, |row| row.bg(rgb(theme::HOVER_BG)))
                .hover(|style| style.bg(rgb(theme::HOVER_BG)))
                .child(tab.label())
                .on_click(ctx.intents.on_click(Intent::ShowSettingsTab(tab)))
        }))
        .child(div().flex_1())
        .child(button(
            "close-settings",
            "Fermer (Échap)",
            ButtonKind::Secondary,
            Some(ctx.intents.on_click(Intent::Cancel)),
        ))
}

/// Titre d'un onglet et son contenu, en colonne.
pub(crate) fn section(title: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(div().text_xl().child(SharedString::from(title.to_owned())))
}

/// Onglet « Audio et micro ».
fn audio_tab(audio: &AudioView, ctx: &Ctx) -> Div {
    let level_hint = match audio.level {
        Some(_) => "Parlez : la barre passe au vert au-dessus du seuil (trait blanc).",
        None => "Niveau du micro indisponible (chaîne audio arrêtée).",
    };
    section(SettingsTab::Audio.label())
        .child(devices(&audio.devices, ctx))
        .child(slider(&audio.threshold, "threshold", ctx))
        .child(meter(audio.level.as_ref(), audio.threshold.permille))
        .child(caption(level_hint))
        .child(slider(&audio.gain, "gain", ctx))
        .child(toggle(
            "noise",
            "Réduction de bruit",
            audio.noise_suppression,
            Intent::ToggleNoiseSuppression,
            ctx,
        ))
        .child(toggle(
            "echo",
            "Annulation d'écho",
            audio.echo_cancellation,
            Intent::ToggleEchoCancellation,
            ctx,
        ))
        .child(toggle(
            "cues",
            "Sons d'interface",
            audio.cues,
            Intent::ToggleCues,
            ctx,
        ))
        .child(slider(&audio.cue_volume, "cue-volume", ctx))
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

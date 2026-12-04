//! Page de réglages en plein écran, onglets à gauche (F61) : audio et micro
//! (F20, F22, F23, F60, F62, F99, F100, F126, F127), identité (F63),
//! journaux (F64) ; et fiche d'un utilisateur (F24).

use disvoice_client_core::app::{
    AudioView, DeviceOption, DevicesView, Intent, KeyPress, MicTestView, ModifierKey, Modifiers,
    PushToTalkView, SettingsTab, SettingsView, UserCardView,
};
use disvoice_client_core::{Activation, MouseButton, NoiseReduction};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, Div, InteractiveElement as _, IntoElement, KeyDownEvent,
    ModifiersChangedEvent, MouseButton as GpuiButton, NavigationDirection, ParentElement as _,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, px, rgb,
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
    let page = div()
        .id("settings-page")
        .absolute()
        .inset_0()
        .flex()
        .bg(rgb(theme::CHAT_BG))
        .text_color(rgb(theme::TEXT))
        .occlude();
    let capturing = matches!(settings, SettingsView::Audio(audio) if audio.push_to_talk.capturing);
    page.when(capturing, |page| capture_mouse(page, ctx))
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

/// Saisie de la touche de push-to-talk (F100) : les boutons de souris
/// autres que le clic gauche, n'importe où sur la page. Le clavier passe par
/// la racine, qui a le focus.
fn capture_mouse(page: Stateful<Div>, ctx: &Ctx) -> Stateful<Div> {
    let buttons = [
        (GpuiButton::Right, MouseButton::Right),
        (GpuiButton::Middle, MouseButton::Middle),
        (
            GpuiButton::Navigate(NavigationDirection::Back),
            MouseButton::Back,
        ),
        (
            GpuiButton::Navigate(NavigationDirection::Forward),
            MouseButton::Forward,
        ),
    ];
    buttons
        .into_iter()
        .fold(page, |page, (gpui_button, button)| {
            let intents = ctx.intents.clone();
            page.on_mouse_down(gpui_button, move |_, _, cx| {
                cx.stop_propagation();
                intents.send(Intent::CaptureMouse(button));
            })
        })
}

/// Touche appuyée pendant la saisie, telle que GPUI la donne. La touche
/// « fn » n'est pas un modificateur : macOS la signale sur les touches de
/// fonction.
pub(crate) fn key_press(event: &KeyDownEvent) -> Intent {
    let modifiers = &event.keystroke.modifiers;
    let held = modifiers.control || modifiers.alt || modifiers.shift || modifiers.platform;
    Intent::CaptureKey(KeyPress {
        key: event.keystroke.key.clone(),
        modifiers: if held {
            Modifiers::Held
        } else {
            Modifiers::None
        },
    })
}

/// Modificateurs tenus, tels que GPUI les donne (la touche « fn » n'en
/// est pas un : macOS la signale sur les touches de fonction). Le modèle
/// décide de ce qu'ils valent pendant la saisie.
pub(crate) fn held_modifiers(event: &ModifiersChangedEvent) -> Intent {
    let modifiers = &event.modifiers;
    let held = [
        (modifiers.control, ModifierKey::Control),
        (modifiers.alt, ModifierKey::Alt),
        (modifiers.shift, ModifierKey::Shift),
        (modifiers.platform, ModifierKey::Command),
    ];
    Intent::ModifiersChanged(
        held.into_iter()
            .filter_map(|(down, key)| down.then_some(key))
            .collect(),
    )
}

/// Onglet « Audio et micro ».
fn audio_tab(audio: &AudioView, ctx: &Ctx) -> Div {
    let activation = activation_settings(audio, ctx);
    section(SettingsTab::Audio.label())
        .child(devices(&audio.devices, ctx))
        .child(choices(
            "MODE D'ACTIVATION",
            "activation",
            Activation::ALL.map(|mode| {
                (
                    mode.label(),
                    mode == audio.activation,
                    Intent::SetActivation(mode),
                )
            }),
            ctx,
        ))
        .child(activation)
        .child(slider(&audio.gain, "gain", ctx.intents))
        .child(choices(
            "RÉDUCTION DE BRUIT",
            "noise",
            NoiseReduction::AVAILABLE.iter().map(|&level| {
                let selected = level == audio.noise_reduction;
                (level.label(), selected, Intent::SetNoiseReduction(level))
            }),
            ctx,
        ))
        .children(
            NoiseReduction::AVAILABLE
                .iter()
                .filter_map(|level| level.caveat())
                .map(caption),
        )
        .children(error_text(audio.noise_notice.as_ref()))
        .child(toggle(
            "echo",
            "Annulation d'écho",
            audio.echo_cancellation,
            Intent::ToggleEchoCancellation,
            ctx,
        ))
        .child(mic_test(&audio.mic_test, ctx))
        .child(toggle(
            "cues",
            "Sons d'interface",
            audio.cues,
            Intent::ToggleCues,
            ctx,
        ))
        .child(slider(&audio.cue_volume, "cue-volume", ctx.intents))
}

/// Réglages du mode choisi : seuil et niveau (activation vocale) ou
/// touche (push-to-talk).
fn activation_settings(audio: &AudioView, ctx: &Ctx) -> Div {
    let level_hint = match audio.level {
        Some(_) => "Parlez : la barre passe au vert au-dessus du seuil (trait blanc).",
        None => "Niveau du micro indisponible (chaîne audio arrêtée).",
    };
    match audio.activation {
        Activation::Voice => div()
            .flex()
            .flex_col()
            .gap_3()
            .child(slider(&audio.threshold, "threshold", ctx.intents))
            .child(meter(audio.level.as_ref(), audio.threshold.permille))
            .child(caption(level_hint)),
        Activation::PushToTalk => push_to_talk(&audio.push_to_talk, ctx),
    }
}

/// Rangée de choix exclusifs, sous un titre.
fn choices<'a>(
    title: &str,
    id: &str,
    options: impl IntoIterator<Item = (&'a str, bool, Intent)>,
    ctx: &Ctx,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(caption(title.to_owned()))
        .child(
            div()
                .flex()
                .gap_2()
                .children(options.into_iter().enumerate().map(
                    |(index, (label, selected, intent))| {
                        chip(
                            SharedString::from(format!("{id}-{index}")),
                            label.to_owned(),
                            selected,
                            Some(ctx.intents.on_click(intent)),
                        )
                    },
                )),
        )
}

/// Touche de push-to-talk et bouton pour la changer (F100, F103).
fn push_to_talk(view: &PushToTalkView, ctx: &Ctx) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(SharedString::from(format!("Touche : {}", view.key)))
                .child(button(
                    "ptt-capture",
                    view.button.clone(),
                    ButtonKind::Secondary,
                    Some(ctx.intents.on_click(Intent::StartKeyCapture)),
                )),
        )
        .children(view.hint.clone().map(caption))
        .children(system_settings(view))
}

/// Bouton qui ouvre les réglages du système où autoriser la lecture des
/// touches, quand le système l'a refusée et sait l'ouvrir (F103).
fn system_settings(view: &PushToTalkView) -> Option<impl IntoElement> {
    let url =
        disvoice_platform::input::permission_settings_url().filter(|_| view.system_settings)?;
    Some(div().child(button(
        "ptt-system-settings",
        "Ouvrir les réglages du système",
        ButtonKind::Secondary,
        Some(move |_: &ClickEvent, _: &mut Window, cx: &mut App| cx.open_url(url)),
    )))
}

/// Zone « Tester mon micro » (F127).
fn mic_test(view: &MicTestView, ctx: &Ctx) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(caption("TESTER MON MICRO"))
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(button(
                    "mic-test",
                    view.label.clone(),
                    ButtonKind::Secondary,
                    Some(ctx.intents.on_click(view.intent.clone())),
                ))
                .child(caption(view.hint.clone())),
        )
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

/// Fiche d'un utilisateur : volume local (F24), micro coupé par un admin
/// (F109) et, pour un admin, la modération vocale (F108, F110, F111).
pub(crate) fn user_card(user: &UserCardView, ctx: &Ctx) -> Div {
    let body = match &user.volume {
        Some(volume) => slider(volume, "user-volume", ctx.intents),
        None => div()
            .text_sm()
            .text_color(rgb(theme::MUTED))
            .child("C'est vous : le volume des autres se règle sur leur fiche."),
    };
    card(&user.nickname)
        .child(body)
        .children(super::moderation::render(user, ctx))
        .child(buttons().child(button(
            "close-user",
            "Fermer",
            ButtonKind::Primary,
            Some(ctx.intents.on_click(Intent::Cancel)),
        )))
}

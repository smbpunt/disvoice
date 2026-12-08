//! Onglet « Audio et micro » (F20, F22, F23, F60, F62, F99, F100, F126,
//! F127) en deux parties (F146) : toujours affichés, les périphériques, le
//! mode d'activation, puis le seuil et le niveau ou la touche avec
//! « Changer la touche » ; repliés sous « Afficher les réglages avancés »,
//! le gain, la réduction de bruit, l'annulation d'écho, « Tester mon
//! micro » et les sons d'interface.

use disvoice_client_core::app::{
    AudioView, DeviceOption, DevicesView, Disclosure, Intent, MicTestView, PushToTalkView,
    SettingsTab,
};
use disvoice_client_core::i18n::{AudioLabel, SettingsText};
use disvoice_client_core::{Activation, NoiseReduction};
use gpui::{Div, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::controls::{chip, meter, slider, toggle};
use super::settings::{section, system_settings};
use super::widgets::{ButtonKind, button, caption, error_text, link};

/// Contenu de l'onglet.
pub(crate) fn render(audio: &AudioView, ctx: &Ctx) -> Div {
    let simple = section(SettingsTab::Audio.text(ctx.lang))
        .child(devices(&audio.devices, ctx))
        .child(choices(
            AudioLabel::ActivationTitle.text(ctx.lang),
            "activation",
            Activation::ALL.map(|mode| {
                (
                    mode.text(ctx.lang),
                    mode == audio.activation,
                    Intent::SetActivation(mode),
                )
            }),
            ctx,
        ))
        .child(activation_settings(audio, ctx))
        .child(div().child(link(
            "audio-advanced",
            audio.advanced.toggle_text(ctx.lang),
            ctx.intents.on_click(Intent::ToggleAdvancedAudio),
        )));
    match audio.advanced {
        Disclosure::Collapsed => simple,
        Disclosure::Expanded => simple.child(advanced(audio, ctx)),
    }
}

/// Réglages avancés, une fois ouverts (F146).
fn advanced(audio: &AudioView, ctx: &Ctx) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(slider(&audio.gain, "gain", ctx.intents))
        .child(choices(
            AudioLabel::NoiseReductionTitle.text(ctx.lang),
            "noise",
            NoiseReduction::AVAILABLE.iter().map(|&level| {
                let selected = level == audio.noise_reduction;
                (
                    level.text(ctx.lang),
                    selected,
                    Intent::SetNoiseReduction(level),
                )
            }),
            ctx,
        ))
        .children(
            NoiseReduction::AVAILABLE
                .iter()
                .filter_map(|level| level.caveat_text(ctx.lang))
                .map(caption),
        )
        .children(error_text(audio.noise_notice.as_ref()))
        .child(toggle(
            "echo",
            AudioLabel::EchoCancellation.text(ctx.lang),
            audio.echo_cancellation,
            Intent::ToggleEchoCancellation,
            ctx,
        ))
        .child(mic_test(&audio.mic_test, ctx))
        .child(toggle(
            "cues",
            AudioLabel::InterfaceSounds.text(ctx.lang),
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
        Some(_) => AudioLabel::LevelHint,
        None => AudioLabel::LevelUnavailable,
    };
    match audio.activation {
        Activation::Voice => div()
            .flex()
            .flex_col()
            .gap_3()
            .child(slider(&audio.threshold, "threshold", ctx.intents))
            .child(meter(audio.level.as_ref(), audio.threshold.permille))
            .child(caption(level_hint.text(ctx.lang))),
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

/// Touche de push-to-talk et lien « Changer la touche » vers l'onglet
/// « Raccourcis » (F100, F103, F142).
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
                .child(SettingsText::PushToTalkKey(view.key.clone()).text(ctx.lang))
                .child(link(
                    "ptt-change",
                    view.link.clone(),
                    ctx.intents.on_click(view.intent.clone()),
                )),
        )
        .children(view.hint.clone().map(caption))
        .children(system_settings(
            "ptt-system-settings",
            view.system_settings,
            ctx.lang,
        ))
}

/// Zone « Tester mon micro » (F127).
fn mic_test(view: &MicTestView, ctx: &Ctx) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(caption(AudioLabel::MicTestTitle.text(ctx.lang)))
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
        DevicesView::Loading => div().child(caption(AudioLabel::SearchingDevices.text(ctx.lang))),
        DevicesView::Failed(error) => div().children(error_text(Some(error))),
        DevicesView::Ready { inputs, outputs } => div()
            .flex()
            .gap_4()
            .child(device_list(
                AudioLabel::InputDevices.text(ctx.lang),
                "input",
                inputs,
                Intent::SelectInput,
                ctx,
            ))
            .child(device_list(
                AudioLabel::OutputDevices.text(ctx.lang),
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

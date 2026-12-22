//! "Audio et micro" tab (F20, F22, F23, F60, F62, F99, F100, F126,
//! F127, F357) in two parts (F146): always displayed, the devices, the
//! activation mode, then the threshold and level or the key with
//! "Changer la touche"; collapsed under "Afficher les réglages avancés",
//! the gain, noise reduction, echo cancellation, "Tester mon
//! micro", the closed microphone alert (F446) and the interface sounds
//! with their list (`settings_cues`).

use disvoice_client_core::app::{
    AudioView, CueIntent, DeviceOption, DevicesView, Disclosure, Intent, MicTestView,
    PushToTalkView, SettingsTab,
};
use disvoice_client_core::i18n::{AudioLabel, SettingsText};
use disvoice_client_core::{Activation, NoiseReduction};
use gpui::{Div, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::controls::{chip, setting, toggle};
use super::settings::{section, system_settings};
use super::settings_cues;
use super::slider::{meter, slider};
use super::widgets::{ButtonKind, button, caption, error_text, link, section_label};

/// Content of the tab.
pub(crate) fn render(audio: &AudioView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let simple = section(SettingsTab::Audio.text(ctx.lang), ctx)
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
            t,
        )));
    match audio.advanced {
        Disclosure::Collapsed => simple,
        Disclosure::Expanded => simple.child(advanced(audio, ctx)),
    }
}

/// Advanced settings, once opened (F146).
fn advanced(audio: &AudioView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .child(slider(&audio.gain, "gain", ctx.intents, t))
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
                .map(|text| caption(text, t)),
        )
        .children(error_text(audio.noise_notice.as_ref(), t))
        .child(toggle(
            "echo",
            AudioLabel::EchoCancellation.text(ctx.lang),
            audio.echo_cancellation,
            Intent::ToggleEchoCancellation,
            ctx,
        ))
        .child(mic_test(&audio.mic_test, ctx))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(t.space.md)
                .child(setting("unheard", &audio.unheard.alert, ctx))
                .child(div().pl(t.space.x2l).child(setting(
                    "unheard-ptt",
                    &audio.unheard.push_to_talk,
                    ctx,
                ))),
        )
        .child(toggle(
            "cues",
            AudioLabel::InterfaceSounds.text(ctx.lang),
            audio.cues,
            Intent::Cues(CueIntent::ToggleAll),
            ctx,
        ))
        .child(slider(&audio.cue_volume, "cue-volume", ctx.intents, t))
        .child(settings_cues::render(&audio.sounds, ctx))
}

/// Settings of the chosen mode: threshold and level (voice activation) or
/// key (push-to-talk).
fn activation_settings(audio: &AudioView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let level_hint = match audio.level {
        Some(_) => AudioLabel::LevelHint,
        None => AudioLabel::LevelUnavailable,
    };
    match audio.activation {
        Activation::Voice => div()
            .flex()
            .flex_col()
            .gap(t.space.xl)
            .child(slider(&audio.threshold, "threshold", ctx.intents, t))
            .child(meter(audio.level.as_ref(), audio.threshold.permille, t))
            .child(caption(level_hint.text(ctx.lang), t)),
        Activation::PushToTalk => push_to_talk(&audio.push_to_talk, ctx),
    }
}

/// Row of exclusive choices, under a title.
fn choices<'a>(
    title: &str,
    id: &str,
    options: impl IntoIterator<Item = (&'a str, bool, Intent)>,
    ctx: &Ctx,
) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.sm)
        .child(caption(title.to_owned(), t).font_weight(t.weight.semibold))
        .child(
            div()
                .flex()
                .gap(t.space.md)
                .children(options.into_iter().enumerate().map(
                    |(index, (label, selected, intent))| {
                        chip(
                            SharedString::from(format!("{id}-{index}")),
                            label.to_owned(),
                            selected,
                            Some(ctx.intents.on_click(intent)),
                            t,
                        )
                    },
                )),
        )
}

/// Push-to-talk key and "Changer la touche" link to the
/// "Raccourcis" tab (F100, F103, F142).
fn push_to_talk(view: &PushToTalkView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .child(
            div()
                .flex()
                .items_center()
                .gap(t.space.xl)
                .child(SettingsText::PushToTalkKey(view.key.clone()).text(ctx.lang))
                .child(link(
                    "ptt-change",
                    view.link.clone(),
                    ctx.intents.on_click(view.intent.clone()),
                    t,
                )),
        )
        .children(view.hint.clone().map(|hint| caption(hint, t)))
        .children(system_settings(
            "ptt-system-settings",
            view.system_settings,
            ctx,
        ))
}

/// "Tester mon micro" area (F127).
fn mic_test(view: &MicTestView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.sm)
        .child(caption(AudioLabel::MicTestTitle.text(ctx.lang), t).font_weight(t.weight.semibold))
        .child(
            div()
                .flex()
                .items_center()
                .gap(t.space.xl)
                .child(button(
                    "mic-test",
                    view.label.clone(),
                    ButtonKind::Secondary,
                    Some(ctx.intents.on_click(view.intent.clone())),
                    t,
                ))
                .child(caption(view.hint.clone(), t)),
        )
}

fn devices(devices: &DevicesView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    match devices {
        DevicesView::Loading => {
            div().child(caption(AudioLabel::SearchingDevices.text(ctx.lang), t))
        }
        DevicesView::Failed(error) => div().children(error_text(Some(error), t)),
        DevicesView::Ready { inputs, outputs } => div()
            .flex()
            .gap(t.space.x2l)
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
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(t.space.sm)
        .child(section_label(title, t))
        .children(options.iter().enumerate().map(|(index, option)| {
            chip(
                SharedString::from(format!("{id}-{index}")),
                option.name.clone(),
                option.selected,
                Some(ctx.intents.on_click(intent(option.choice.clone()))),
                t,
            )
            .truncate()
        }))
}

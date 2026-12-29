//! Panels on screen: settings page (audio F20 F22 F23 F60 F146,
//! shortcuts F142, profile F304 and identity F03, about F147 to F149),
//! admin token (F42), member card (F306, in [`super::member_card`]); the
//! administration menu is in [`super::admin`].

use super::super::intent::{Intent, SettingsTab, Slider};
use super::super::model::AppModel;
use super::super::panels::identity::{IdentityPanel, IdentityStage, Outcome, Reason};
use super::super::panels::settings::SettingsPage;
use super::super::panels::{DeviceList, Panel, SettingsPanel, TokenPanel};
use super::super::sliders;
use super::super::states::ServerStates;
use super::panel_types::{
    AudioView, DeviceOption, DevicesView, IdentityView, LevelView, MicTestView, PushToTalkView,
    SettingsView, SliderView, TokenView,
};
use super::{
    ModalView, about, admin, appearance, field_view, member_card, music_card, profile,
    settings_cues, shortcuts,
};
use crate::audio::{Activation, DeviceChoice, DeviceInfo, MicTestPhase, NoiseStatus, Toggle};
use crate::i18n::{Lang, SettingsLabel, SettingsText};
use crate::input::InputError;

/// Open panel, to display over the screen.
pub(super) fn view(model: &AppModel, states: &dyn ServerStates) -> Option<ModalView> {
    let panel = model.panel.as_ref()?;
    match panel {
        Panel::Settings(settings) => Some(ModalView::Settings(Box::new(settings_view(
            model, settings, states,
        )))),
        Panel::Admin(panel) => {
            admin::view(model, panel, states).map(|view| ModalView::Admin(Box::new(view)))
        }
        Panel::Token(token) => Some(ModalView::AdminToken(token_view(token, model.lang()))),
        Panel::MemberCard(card) => {
            member_card::view(model, card, states).map(|view| ModalView::MemberCard(Box::new(view)))
        }
        Panel::Music(card) => music_card::floating(model, card, states)
            .map(|view| ModalView::MusicCard(Box::new(view))),
        Panel::Group(group) => super::groups::panel(model, group, states),
    }
}

fn settings_view(
    model: &AppModel,
    panel: &SettingsPanel,
    states: &dyn ServerStates,
) -> SettingsView {
    match &panel.page {
        SettingsPage::Audio => SettingsView::Audio(Box::new(audio_view(model, &panel.devices))),
        SettingsPage::Shortcuts(shortcuts) => {
            SettingsView::Shortcuts(shortcuts::view(model, shortcuts, states))
        }
        SettingsPage::Notifications => {
            SettingsView::Notifications(Box::new(super::notifications::view(model)))
        }
        SettingsPage::Appearance => SettingsView::Appearance(Box::new(appearance::view(model))),
        SettingsPage::Profile(page) => {
            SettingsView::Profile(Box::new(profile::view(model, page, states)))
        }
        SettingsPage::About => SettingsView::About(Box::new(about::view(model, panel))),
    }
}

fn audio_view(model: &AppModel, devices: &DeviceList) -> AudioView {
    let audio = &model.prefs.audio;
    let lang = model.lang();
    let devices = match devices {
        DeviceList::Loading => DevicesView::Loading,
        DeviceList::Failed(error) => DevicesView::Failed(error.text(lang).to_owned()),
        DeviceList::Ready { inputs, outputs } => DevicesView::Ready {
            inputs: options(inputs, &audio.input, lang),
            outputs: options(outputs, &audio.output, lang),
        },
    };
    AudioView {
        devices,
        activation: audio.activation,
        push_to_talk: push_to_talk_view(model),
        advanced: model.prefs.advanced,
        threshold: slider(
            model,
            Slider::Threshold,
            SettingsLabel::ThresholdSlider.text(lang),
        ),
        gain: slider(model, Slider::Gain, SettingsLabel::GainSlider.text(lang)),
        level: model.level.map(|level| LevelView {
            permille: sliders::level_permille(level),
            above_threshold: level.exceeds(audio.threshold),
        }),
        noise_reduction: model.noise_status.applied(audio.noise_reduction),
        noise_notice: noise_notice(model, lang),
        mic_test: mic_test_view(model.mic_test, lang),
        echo_cancellation: audio.echo_cancellation == Toggle::On,
        unheard: super::unheard::settings(model),
        cues: model.prefs.cues.enabled() == Toggle::On,
        cue_volume: slider(
            model,
            Slider::CueVolume,
            SettingsLabel::CueVolumeSlider.text(lang),
        ),
        sounds: settings_cues::cue_sections(model),
    }
}

/// Why the chosen "Advanced" is not the level applied (F126); nothing once
/// another level is chosen, even before the audio chain has followed.
fn noise_notice(model: &AppModel, lang: Lang) -> Option<String> {
    let chosen = model.prefs.audio.noise_reduction;
    if model.noise_status.applied(chosen) == chosen {
        return None;
    }
    let label = match model.noise_status {
        NoiseStatus::AsChosen => return None,
        NoiseStatus::AdvancedTooSlow => SettingsLabel::AdvancedTooSlow,
        NoiseStatus::AdvancedFailed => SettingsLabel::AdvancedFailed,
    };
    Some(label.text(lang).to_owned())
}

/// Chosen key, link to the "Shortcuts" tab where it is changed
/// (F142) and instruction: listening unavailable (F103) or key to choose.
fn push_to_talk_view(model: &AppModel) -> PushToTalkView {
    let lang = model.lang();
    let key = model
        .prefs
        .push_to_talk
        .as_ref()
        .map(|binding| binding.text(lang));
    let hint = if let Some(error) = &model.input_error {
        Some(SettingsText::InputProblem(error.clone()).text(lang))
    } else if key.is_none() && model.prefs.audio.activation == Activation::PushToTalk {
        Some(SettingsLabel::ChooseKey.text(lang).to_owned())
    } else {
        None
    };
    PushToTalkView {
        key: key.unwrap_or_else(|| SettingsLabel::NoKey.text(lang).to_owned()),
        link: SettingsLabel::ChangeKey.text(lang).to_owned(),
        intent: Intent::ShowSettingsTab(SettingsTab::Shortcuts),
        hint,
        system_settings: model.input_error == Some(InputError::PermissionDenied),
    }
}

/// Button and explanation of the "Test my microphone" area (F127).
fn mic_test_view(phase: MicTestPhase, lang: Lang) -> MicTestView {
    let (label, intent, hint) = match phase {
        MicTestPhase::Idle => (
            SettingsLabel::MicTestStart,
            Intent::StartMicTest,
            SettingsLabel::MicTestIdleHint,
        ),
        MicTestPhase::Recording => (
            SettingsLabel::MicTestStop,
            Intent::StopMicTest,
            SettingsLabel::MicTestRecordingHint,
        ),
        MicTestPhase::Playing => (
            SettingsLabel::MicTestStopPlayback,
            Intent::StopMicTest,
            SettingsLabel::MicTestPlayingHint,
        ),
    };
    MicTestView {
        label: label.text(lang).to_owned(),
        intent,
        hint: hint.text(lang).to_owned(),
    }
}

/// "System default" then each device; a saved choice
/// that is absent stays displayed, so that one sees what is requested.
fn options(devices: &[DeviceInfo], current: &DeviceChoice, lang: Lang) -> Vec<DeviceOption> {
    let mut options = vec![DeviceOption {
        choice: DeviceChoice::SystemDefault,
        name: SettingsLabel::SystemDefaultDevice.text(lang).to_owned(),
        selected: *current == DeviceChoice::SystemDefault,
    }];
    options.extend(devices.iter().map(|device| {
        let choice = DeviceChoice::Device(device.id.clone());
        DeviceOption {
            selected: *current == choice,
            choice,
            name: device.name.clone(),
        }
    }));
    if !options.iter().any(|option| option.selected)
        && let DeviceChoice::Device(id) = current
    {
        options.push(DeviceOption {
            choice: current.clone(),
            name: SettingsText::AbsentDevice(id.clone()).text(lang),
            selected: true,
        });
    }
    options
}

pub(super) fn slider(model: &AppModel, slider: Slider, label: &str) -> SliderView {
    let value = model.slider_value(slider).unwrap_or_default();
    let lang = model.lang();
    SliderView {
        slider,
        label: label.to_owned(),
        value: sliders::text_in(slider, value, lang),
        permille: sliders::permille_of(slider, value),
    }
}

pub(super) fn identity_view(model: &AppModel, panel: &IdentityPanel) -> IdentityView {
    let lang = model.lang();
    let confirm = match &panel.stage {
        IdentityStage::ConfirmImport(path) => {
            Some(SettingsText::ConfirmImport(path.display().to_string()).text(lang))
        }
        IdentityStage::Editing | IdentityStage::Busy => None,
    };
    let (message, error) = match &panel.outcome {
        Some(Outcome::Done(text)) => (Some(text.text(lang).to_owned()), None),
        Some(Outcome::Failed(Reason::Path(label))) => (None, Some(label.text(lang).to_owned())),
        Some(Outcome::Failed(Reason::Said(text))) => (None, Some(text.text(lang).to_owned())),
        None => (None, None),
    };
    IdentityView {
        public_key: model.public_key.clone(),
        path: field_view(&panel.path),
        confirm,
        message,
        error,
        busy: panel.stage == IdentityStage::Busy,
    }
}

fn token_view(panel: &TokenPanel, lang: Lang) -> TokenView {
    TokenView {
        token: field_view(&panel.token),
        error: panel
            .error
            .as_ref()
            .map(|error| error.text(lang).to_owned()),
        busy: panel.sent,
    }
}

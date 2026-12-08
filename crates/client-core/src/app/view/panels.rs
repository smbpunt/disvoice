//! Panneaux à l'écran : page de réglages (audio F20 F22 F23 F60 F146,
//! raccourcis F142, identité F03, à propos F147 à F149), jeton admin (F42),
//! fiche d'un utilisateur (F24) ; le menu d'administration est dans
//! [`super::admin`].

use super::super::intent::{Intent, SettingsTab, Slider};
use super::super::model::AppModel;
use super::super::panels::identity::{IdentityPanel, IdentityStage, Outcome, Reason};
use super::super::panels::settings::SettingsPage;
use super::super::panels::{DeviceList, Panel, SettingsPanel, TokenPanel, UserCard};
use super::super::sliders;
use super::super::states::ServerStates;
use super::panel_types::{
    AudioView, DeviceOption, DevicesView, IdentityView, LevelView, MicTestView, PushToTalkView,
    SettingsView, SliderView, TokenView, UserCardView,
};
use super::{ModalView, about, admin, appearance, field_view, moderation, shortcuts, voice};
use crate::audio::{Activation, DeviceChoice, DeviceInfo, MicTestPhase, NoiseStatus, Toggle};
use crate::i18n::{Lang, SettingsLabel, SettingsText};
use crate::input::InputError;

/// Panneau ouvert, à afficher par-dessus l'écran.
pub(super) fn view(model: &AppModel, states: &dyn ServerStates) -> Option<ModalView> {
    let panel = model.panel.as_ref()?;
    match panel {
        Panel::Settings(settings) => Some(ModalView::Settings(Box::new(settings_view(
            model, settings,
        )))),
        Panel::Admin(panel) => {
            admin::view(panel, states, model.lang()).map(|view| ModalView::Admin(Box::new(view)))
        }
        Panel::Token(token) => Some(ModalView::AdminToken(token_view(token, model.lang()))),
        Panel::User(card) => user_view(model, *card, states).map(ModalView::User),
    }
}

fn settings_view(model: &AppModel, panel: &SettingsPanel) -> SettingsView {
    match &panel.page {
        SettingsPage::Audio => SettingsView::Audio(Box::new(audio_view(model, &panel.devices))),
        SettingsPage::Shortcuts(shortcuts) => {
            SettingsView::Shortcuts(shortcuts::view(model, shortcuts))
        }
        SettingsPage::Appearance => SettingsView::Appearance(appearance::view(model)),
        SettingsPage::Identity(identity) => SettingsView::Identity(identity_view(model, identity)),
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
        noise_reduction: audio.noise_reduction,
        noise_notice: noise_notice(model.noise_status, lang),
        mic_test: mic_test_view(model.mic_test, lang),
        echo_cancellation: audio.echo_cancellation == Toggle::On,
        cues: audio.cues == Toggle::On,
        cue_volume: slider(
            model,
            Slider::CueVolume,
            SettingsLabel::CueVolumeSlider.text(lang),
        ),
    }
}

/// Avertissement quand « Avancée » est choisie mais indisponible (F126).
fn noise_notice(status: NoiseStatus, lang: Lang) -> Option<String> {
    match status {
        NoiseStatus::AsChosen => None,
        NoiseStatus::AdvancedUnavailable => {
            Some(SettingsLabel::AdvancedUnavailable.text(lang).to_owned())
        }
    }
}

/// Touche choisie, lien vers l'onglet « Raccourcis » où elle se change
/// (F142) et consigne : écoute indisponible (F103) ou touche à choisir.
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

/// Bouton et explication de la zone « Tester mon micro » (F127).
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

/// « Par défaut du système » puis chaque périphérique ; un choix enregistré
/// mais absent reste affiché, pour qu'on voie ce qui est demandé.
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
        cells: sliders::cells(slider),
        lit: sliders::lit_cells(slider, value),
    }
}

fn identity_view(model: &AppModel, panel: &IdentityPanel) -> IdentityView {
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

fn user_view(model: &AppModel, card: UserCard, states: &dyn ServerStates) -> Option<UserCardView> {
    let state = states.state(card.server)?;
    let me = card.user == state.user_id();
    Some(UserCardView {
        nickname: voice::nickname(state, card.user),
        volume: (!me).then(|| {
            let label = SettingsLabel::UserVolumeSlider.text(model.lang());
            slider(model, Slider::UserVolume(card.user), label)
        }),
        server_muted: state.is_server_muted(card.user),
        moderation: moderation::menu(state, card.user, model.lang()),
    })
}

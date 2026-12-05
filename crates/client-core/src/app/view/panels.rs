//! Panneaux à l'écran : page de réglages (audio F20 F22 F23 F60, identité
//! F03, journaux F64), jeton admin (F42), fiche d'un utilisateur (F24) ;
//! le menu d'administration est dans [`super::admin`].

use super::super::intent::{Intent, Slider};
use super::super::model::{AppModel, input_problem};
use super::super::panels::identity::{IdentityPanel, IdentityStage, Outcome};
use super::super::panels::settings::{AudioPanel, KeyCapture, LogPanel, SettingsPage};
use super::super::panels::{DeviceList, Panel, SettingsPanel, TokenPanel, UserCard};
use super::super::sliders;
use super::super::states::ServerStates;
use super::panel_types::{
    AudioView, DeviceOption, DevicesView, IdentityView, LevelView, LogsView, MicTestView,
    PushToTalkView, SettingsView, SliderView, TokenView, UserCardView,
};
use super::{ModalView, admin, field_view, moderation, shortcuts, voice};
use crate::audio::{Activation, DeviceChoice, DeviceInfo, MicTestPhase, NoiseStatus, Toggle};
use crate::input::InputError;

/// Panneau ouvert, à afficher par-dessus l'écran.
pub(super) fn view(model: &AppModel, states: &dyn ServerStates) -> Option<ModalView> {
    let panel = model.panel.as_ref()?;
    match panel {
        Panel::Settings(settings) => Some(ModalView::Settings(Box::new(settings_view(
            model, settings,
        )))),
        Panel::Admin(panel) => {
            admin::view(panel, states).map(|view| ModalView::Admin(Box::new(view)))
        }
        Panel::Token(token) => Some(ModalView::AdminToken(token_view(token))),
        Panel::User(card) => user_view(model, *card, states).map(ModalView::User),
    }
}

fn settings_view(model: &AppModel, panel: &SettingsPanel) -> SettingsView {
    match &panel.page {
        SettingsPage::Audio(audio) => {
            SettingsView::Audio(Box::new(audio_view(model, &panel.devices, audio)))
        }
        SettingsPage::Identity(identity) => SettingsView::Identity(identity_view(model, identity)),
        SettingsPage::Logs(logs) => SettingsView::Logs(logs_view(logs)),
    }
}

fn audio_view(model: &AppModel, devices: &DeviceList, panel: &AudioPanel) -> AudioView {
    let audio = &model.prefs.audio;
    let devices = match devices {
        DeviceList::Loading => DevicesView::Loading,
        DeviceList::Failed(error) => DevicesView::Failed(error.clone()),
        DeviceList::Ready { inputs, outputs } => DevicesView::Ready {
            inputs: options(inputs, &audio.input),
            outputs: options(outputs, &audio.output),
        },
    };
    AudioView {
        devices,
        activation: audio.activation,
        push_to_talk: push_to_talk_view(model, panel),
        shortcuts: shortcuts::view(model, panel),
        threshold: slider(model, Slider::Threshold, "Seuil d'activation vocale"),
        gain: slider(model, Slider::Gain, "Gain du micro"),
        level: model.level.map(|level| LevelView {
            permille: sliders::level_permille(level),
            above_threshold: level.exceeds(audio.threshold),
        }),
        noise_reduction: audio.noise_reduction,
        noise_notice: noise_notice(model.noise_status),
        mic_test: mic_test_view(model.mic_test),
        echo_cancellation: audio.echo_cancellation == Toggle::On,
        cues: audio.cues == Toggle::On,
        cue_volume: slider(model, Slider::CueVolume, "Volume des sons"),
    }
}

/// Avertissement quand « Avancée » est choisie mais indisponible (F126).
fn noise_notice(status: NoiseStatus) -> Option<String> {
    match status {
        NoiseStatus::AsChosen => None,
        NoiseStatus::AdvancedUnavailable => Some(
            "« Avancée » indisponible sur cette machine : « Standard » est appliqué.".to_owned(),
        ),
    }
}

/// Touche choisie et consigne : saisie en cours, touche refusée, écoute
/// indisponible (F103) ou touche à choisir.
fn push_to_talk_view(model: &AppModel, panel: &AudioPanel) -> PushToTalkView {
    let key = model
        .prefs
        .push_to_talk
        .as_ref()
        .map(|binding| binding.label());
    let capturing = matches!(panel.capture, KeyCapture::PushToTalk(_));
    let hint = if capturing {
        Some(panel.capture_error.clone().unwrap_or_else(|| {
            "Appuyez sur une touche ou un bouton de souris (Échap : annuler).".to_owned()
        }))
    } else if let Some(error) = &model.input_error {
        Some(input_problem(error))
    } else if key.is_none() && model.prefs.audio.activation == Activation::PushToTalk {
        Some("Choisissez une touche : sans elle, le micro reste fermé.".to_owned())
    } else {
        None
    };
    PushToTalkView {
        key: key.unwrap_or_else(|| "Aucune".to_owned()),
        button: if capturing {
            "Appuyez…"
        } else {
            "Changer la touche"
        }
        .to_owned(),
        capturing,
        hint,
        system_settings: !capturing && model.input_error == Some(InputError::PermissionDenied),
    }
}

/// Bouton et explication de la zone « Tester mon micro » (F127).
fn mic_test_view(phase: MicTestPhase) -> MicTestView {
    let (label, intent, hint) = match phase {
        MicTestPhase::Idle => (
            "Tester mon micro",
            Intent::StartMicTest,
            "Enregistre jusqu'à 20 secondes, puis rejoue avec le traitement choisi. \
             Rien n'est envoyé.",
        ),
        MicTestPhase::Recording => (
            "Arrêter et réécouter",
            Intent::StopMicTest,
            "Enregistrement : parlez (20 secondes au plus).",
        ),
        MicTestPhase::Playing => (
            "Arrêter la relecture",
            Intent::StopMicTest,
            "Relecture avec le traitement choisi.",
        ),
    };
    MicTestView {
        label: label.to_owned(),
        intent,
        hint: hint.to_owned(),
    }
}

/// « Par défaut du système » puis chaque périphérique ; un choix enregistré
/// mais absent reste affiché, pour qu'on voie ce qui est demandé.
fn options(devices: &[DeviceInfo], current: &DeviceChoice) -> Vec<DeviceOption> {
    let mut options = vec![DeviceOption {
        choice: DeviceChoice::SystemDefault,
        name: "Par défaut du système".to_owned(),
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
            name: format!("{id} (absent)"),
            selected: true,
        });
    }
    options
}

pub(super) fn slider(model: &AppModel, slider: Slider, label: &str) -> SliderView {
    let value = model.slider_value(slider).unwrap_or_default();
    SliderView {
        slider,
        label: label.to_owned(),
        value: sliders::text(slider, value),
        permille: sliders::permille_of(slider, value),
        cells: sliders::cells(slider),
        lit: sliders::lit_cells(slider, value),
    }
}

fn identity_view(model: &AppModel, panel: &IdentityPanel) -> IdentityView {
    let confirm = match &panel.stage {
        IdentityStage::ConfirmImport(path) => Some(format!(
            "Importer {} remplacera votre identité actuelle. Sans export préalable, elle \
             sera perdue, avec vos rôles sur chaque serveur. Les connexions seront refaites.",
            path.display()
        )),
        IdentityStage::Editing | IdentityStage::Busy => None,
    };
    let (message, error) = match &panel.outcome {
        Some(Outcome::Done(text)) => (Some(text.clone()), None),
        Some(Outcome::Failed(text)) => (None, Some(text.clone())),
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

fn logs_view(panel: &LogPanel) -> LogsView {
    LogsView {
        filter: panel.filter,
        lines: panel.buffer.newest_first(panel.filter),
        error: panel.error.clone(),
    }
}

fn token_view(panel: &TokenPanel) -> TokenView {
    TokenView {
        token: field_view(&panel.token),
        error: panel.error.clone(),
        busy: panel.sent,
    }
}

fn user_view(model: &AppModel, card: UserCard, states: &dyn ServerStates) -> Option<UserCardView> {
    let state = states.state(card.server)?;
    let me = card.user == state.user_id();
    Some(UserCardView {
        nickname: voice::nickname(state, card.user),
        volume: (!me).then(|| slider(model, Slider::UserVolume(card.user), "Volume")),
        server_muted: state.is_server_muted(card.user),
        moderation: moderation::menu(state, card.user),
    })
}

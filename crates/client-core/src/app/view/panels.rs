//! Panneaux à l'écran : page de réglages (audio F20 F22 F23 F60, identité
//! F03, journaux F64), jeton admin (F42), fiche d'un utilisateur (F24) ;
//! le menu d'administration est dans [`super::admin`].

use super::super::intent::Slider;
use super::super::model::AppModel;
use super::super::panels::identity::{IdentityPanel, IdentityStage, Outcome};
use super::super::panels::settings::{LogPanel, SettingsPage};
use super::super::panels::{DeviceList, Panel, SettingsPanel, TokenPanel, UserCard};
use super::super::sliders;
use super::super::states::ServerStates;
use super::panel_types::{
    AudioView, DeviceOption, DevicesView, IdentityView, LevelView, LogsView, SettingsView,
    SliderView, TokenView, UserCardView,
};
use super::{ModalView, admin, field_view, voice};
use crate::audio::{DeviceChoice, DeviceInfo, Toggle};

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
        SettingsPage::Audio => SettingsView::Audio(audio_view(model, &panel.devices)),
        SettingsPage::Identity(identity) => SettingsView::Identity(identity_view(model, identity)),
        SettingsPage::Logs(logs) => SettingsView::Logs(logs_view(logs)),
    }
}

fn audio_view(model: &AppModel, devices: &DeviceList) -> AudioView {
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
        threshold: slider(model, Slider::Threshold, "Seuil d'activation vocale"),
        gain: slider(model, Slider::Gain, "Gain du micro"),
        level: model.level.map(|level| LevelView {
            permille: sliders::level_permille(level),
            above_threshold: level.exceeds(audio.threshold),
        }),
        noise_suppression: audio.noise_suppression == Toggle::On,
        echo_cancellation: audio.echo_cancellation == Toggle::On,
        cues: audio.cues == Toggle::On,
        cue_volume: slider(model, Slider::CueVolume, "Volume des sons"),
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

fn slider(model: &AppModel, slider: Slider, label: &str) -> SliderView {
    let value = model.slider_value(slider).unwrap_or_default();
    SliderView {
        slider,
        label: label.to_owned(),
        value: sliders::text(slider, value),
        permille: sliders::permille_of(slider, value),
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
    })
}

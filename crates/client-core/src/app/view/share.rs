//! Partage d'écran à l'écran : projection de l'état du partage (modèle)
//! et des partages annoncés par le serveur (état du serveur).

use disvoice_protocol::{ChannelId, Role, ShareAudio, ShareSource};

use super::super::intent::Slider;
use super::super::model::share_viewer::ViewerPlace;
use super::super::model::{AppModel, Outgoing, PickerStage, Watching};
use super::super::states::ServerStates;
use super::panels::slider;
use super::share_types::{
    PickerStageView, PickerView, SendingView, ShareButtonView, ShareItemView, ShareView,
    SourceItemView, ViewerView,
};
use super::voice::nickname;
use crate::media::{Definition, ShareSupport, Smoothness, SourceOption};
use crate::servers::ServerId;
use crate::state::ServerState;

/// Ce qui est partagé, en clair.
fn source_text(source: ShareSource) -> &'static str {
    match source {
        ShareSource::Screen => "son écran",
        ShareSource::Window => "une fenêtre",
    }
}

/// Son propre partage, en clair.
fn own_text(source: ShareSource) -> &'static str {
    match source {
        ShareSource::Screen => "Vous partagez votre écran",
        ShareSource::Window => "Vous partagez une fenêtre",
    }
}

/// Partage d'écran, hors de la liste des canaux.
pub(super) fn view(model: &AppModel, states: &dyn ServerStates) -> ShareView {
    let share = &model.share;
    let in_voice = model.voice_place(states).is_some();
    ShareView {
        button: in_voice.then(|| button(model)),
        sending: sending(model, states),
        picker: match &share.outgoing {
            Outgoing::Picker(stage) => Some(picker(model, stage)),
            Outgoing::Idle | Outgoing::Announcing { .. } | Outgoing::Live { .. } => None,
        },
        viewer: viewer(model, states),
    }
}

fn button(model: &AppModel) -> ShareButtonView {
    match model.share.support {
        ShareSupport::Unavailable(reason) => ShareButtonView {
            enabled: false,
            hint: format!("Partage d'écran indisponible : {reason}"),
        },
        ShareSupport::Available => {
            let idle = model.share.outgoing == Outgoing::Idle;
            ShareButtonView {
                enabled: idle,
                hint: if idle {
                    "Partager votre écran ou une fenêtre".to_owned()
                } else {
                    "Partage déjà en cours".to_owned()
                },
            }
        }
    }
}

/// Indicateur permanent du partage émis (F117), son absent (F122), image
/// trop lourde pour le plafond (F125).
fn sending(model: &AppModel, states: &dyn ServerStates) -> Option<SendingView> {
    let (source, audio, live, too_large) = match model.share.outgoing {
        Outgoing::Announcing { source, audio } => (source, audio, false, false),
        Outgoing::Live {
            source,
            audio,
            too_large,
        } => (source, audio, true, too_large),
        Outgoing::Idle | Outgoing::Picker(_) => return None,
    };
    let label = if live {
        own_text(source).to_owned()
    } else {
        "Annonce du partage…".to_owned()
    };
    let cap = model
        .share
        .place
        .and_then(|(server, _)| states.state(server))
        .map(|state| state.share_max_bitrate().kbps());
    let error = (too_large).then(|| {
        let cap = cap.map_or_else(String::new, |kbps| format!(" ({} Mbit/s)", kbps / 1000));
        format!(
            "Image trop lourde pour le débit permis par le serveur{cap} : rien ne part. \
             Partagez une fenêtre plus petite ou passez en 1080p."
        )
    });
    Some(SendingView {
        label,
        live,
        silent: (audio == ShareAudio::Silent)
            .then(|| "Sans son : le système ne capture pas le son de cette source".to_owned()),
        error,
    })
}

fn picker(model: &AppModel, stage: &PickerStage) -> PickerView {
    let quality = model.share.quality;
    let stage_view = match stage {
        PickerStage::Loading => PickerStageView::Loading,
        PickerStage::List(sources) => {
            PickerStageView::List(sources.iter().enumerate().map(source_item).collect())
        }
        PickerStage::SystemReady => PickerStageView::System,
        PickerStage::Opening { system: true } => PickerStageView::Waiting(
            "Choisissez l'écran ou la fenêtre dans la fenêtre du système".to_owned(),
        ),
        PickerStage::Opening { system: false } => {
            PickerStageView::Waiting("Ouverture de la source…".to_owned())
        }
    };
    PickerView {
        can_change_quality: model.share.quality_open(),
        stage: stage_view,
        definition: match quality.definition {
            Definition::FullHd => "Définition : 1080p",
            Definition::Source => "Définition : Source (jusqu'à 1440p)",
        }
        .to_owned(),
        smoothness: match quality.smoothness {
            Smoothness::Standard => "Rythme : 30 images/s",
            Smoothness::Fluid => "Rythme : Fluide (60 images/s)",
        }
        .to_owned(),
    }
}

fn source_item((index, source): (usize, &SourceOption)) -> SourceItemView {
    let kind = match source.kind {
        ShareSource::Screen => "Écran",
        ShareSource::Window => "Fenêtre",
    };
    let process = source.process.as_deref().map(|name| format!(" · {name}"));
    let minimized = if source.minimized {
        " · réduite : restaurez-la pour la montrer"
    } else {
        ""
    };
    SourceItemView {
        index,
        title: source.title.clone(),
        detail: format!("{kind}{}{minimized}", process.unwrap_or_default()),
    }
}

fn viewer(model: &AppModel, states: &dyn ServerStates) -> Option<ViewerView> {
    let (server, channel) = model.share.place?;
    let (sharer, waiting) = match model.share.watching {
        Watching::None => return None,
        Watching::Requested { sharer, .. } => (sharer, true),
        Watching::Viewing { sharer } => (sharer, false),
    };
    let state = states.state(server)?;
    let info = state
        .shares()
        .iter()
        .find(|share| share.user_id == sharer && share.channel_id == channel);
    let name = nickname(state, sharer);
    let title = match info.map(|share| share.source) {
        Some(ShareSource::Window) => format!("Fenêtre de {name}"),
        Some(ShareSource::Screen) | None => format!("Écran de {name}"),
    };
    let silent = info.is_some_and(|share| share.audio == ShareAudio::Silent);
    let place = model.share.viewer;
    Some(ViewerView {
        server,
        sharer,
        title,
        waiting,
        status: if waiting {
            Some("Demande de l'image…".to_owned())
        } else {
            silent.then(|| "Sans son".to_owned())
        },
        volume: slider(model, Slider::ShareVolume, "Volume du partage"),
        place,
        fullscreen_button: if place.fullscreen() {
            "Quitter le plein écran"
        } else {
            "Plein écran"
        }
        .to_owned(),
        window_button: place == ViewerPlace::Panel,
        window_title: format!("{name} — partage d'écran"),
        reminder: place
            .window_open()
            .then(|| format!("Partage de {name} ouvert dans une fenêtre")),
        window: model.prefs.viewer_window.clone(),
    })
}

/// Partages en cours dans un canal vocal (F120), avec « Regarder » dans
/// son propre vocal et « Arrêter » pour un admin (F124).
pub(super) fn items(
    model: &AppModel,
    server: ServerId,
    state: &ServerState,
    channel: ChannelId,
    in_voice: bool,
) -> Vec<ShareItemView> {
    let here = model
        .share
        .place
        .is_none_or(|place| place == (server, channel));
    let watched = here.then_some(model.share.watching.sharer()).flatten();
    // « Regarder » seulement une fois la liaison vocale établie : avant,
    // le modèle refuserait la demande.
    let linked = in_voice && model.voice_linked(server, channel);
    state
        .shares()
        .iter()
        .filter(|share| share.channel_id == channel)
        .map(|share| {
            let mine = share.user_id == state.user_id();
            let label = if mine {
                own_text(share.source).to_owned()
            } else {
                let name = nickname(state, share.user_id);
                format!("{name} partage {}", source_text(share.source))
            };
            ShareItemView {
                sharer: share.user_id,
                label,
                silent: share.audio == ShareAudio::Silent,
                watching: watched == Some(share.user_id),
                can_watch: linked && !mine && model.share.can_watch,
                can_stop: state.role() == Role::Admin && !mine,
            }
        })
        .collect()
}

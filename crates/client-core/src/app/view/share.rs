//! Partage d'écran à l'écran : projection de l'état du partage (modèle)
//! et des partages annoncés par le serveur (état du serveur).

use disvoice_protocol::{ChannelId, Role, ShareAudio};

use super::super::intent::Slider;
use super::super::model::share_viewer::{ViewerOrigin, ViewerPlace};
use super::super::model::{AppModel, Outgoing, PickerStage, Watching};
use super::super::states::ServerStates;
use super::panels::slider;
use super::share_types::{
    PickerStageView, PickerView, SendingView, ShareButtonView, ShareItemView, ShareView,
    SourceItemView, ViewerView,
};
use super::voice::nickname;
use super::{CallShareView, ShareStage};
use crate::i18n::{Lang, ShareLabel, ShareText};
use crate::media::{ShareSupport, SourceOption, SourceTitle};
use crate::servers::ServerId;
use crate::state::ServerState;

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
    let lang = model.lang();
    match model.share.support {
        ShareSupport::Unavailable(reason) => ShareButtonView {
            enabled: false,
            hint: ShareText::Unavailable(reason).text(lang),
        },
        ShareSupport::Available => {
            let idle = model.share.outgoing == Outgoing::Idle;
            let hint = if idle {
                ShareLabel::ShareButton
            } else {
                ShareLabel::AlreadySharing
            };
            ShareButtonView {
                enabled: idle,
                hint: hint.text(lang).to_owned(),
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
    let lang = model.lang();
    let label = if live {
        ShareLabel::Own(source)
    } else {
        ShareLabel::Announcing
    };
    let cap = model
        .share
        .place
        .and_then(|(server, _)| states.state(server))
        .map(|state| state.share_max_bitrate().kbps());
    let error = too_large.then(|| ShareText::TooLarge(cap.map(|kbps| kbps / 1000)).text(lang));
    Some(SendingView {
        label: label.text(lang).to_owned(),
        live,
        silent: (audio == ShareAudio::Silent)
            .then(|| ShareLabel::SilentSource.text(lang).to_owned()),
        error,
    })
}

fn picker(model: &AppModel, stage: &PickerStage) -> PickerView {
    let quality = model.share.quality;
    let lang = model.lang();
    let waiting = |label: ShareLabel| PickerStageView::Waiting(label.text(lang).to_owned());
    let stage_view = match stage {
        PickerStage::Loading => PickerStageView::Loading,
        PickerStage::List(sources) => PickerStageView::List(
            sources
                .iter()
                .enumerate()
                .map(|item| source_item(item, lang))
                .collect(),
        ),
        PickerStage::SystemReady => PickerStageView::System,
        PickerStage::Opening { system: true } => waiting(ShareLabel::ChooseInSystem),
        PickerStage::Opening { system: false } => waiting(ShareLabel::Opening),
    };
    PickerView {
        can_change_quality: model.share.quality_open(),
        stage: stage_view,
        definition: ShareLabel::Definition(quality.definition)
            .text(lang)
            .to_owned(),
        smoothness: ShareLabel::Smoothness(quality.smoothness)
            .text(lang)
            .to_owned(),
    }
}

fn source_item((index, source): (usize, &SourceOption), lang: Lang) -> SourceItemView {
    let kind = ShareLabel::SourceKind(source.kind).text(lang);
    let process = source.process.as_deref().map(|name| format!(" · {name}"));
    let minimized = if source.minimized {
        ShareLabel::Minimized.text(lang)
    } else {
        ""
    };
    SourceItemView {
        index,
        title: match &source.title {
            SourceTitle::Screen(screen) => ShareText::Screen(*screen).text(lang),
            SourceTitle::Window(title) => title.clone(),
        },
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
    let lang = model.lang();
    let title = ShareText::SharedBy(info.map(|share| share.source), name.clone()).text(lang);
    let silent = info.is_some_and(|share| share.audio == ShareAudio::Silent);
    let place = model.share.viewer;
    let status = if waiting {
        Some(ShareLabel::RequestingImage)
    } else {
        silent.then_some(ShareLabel::Silent)
    };
    let fullscreen_button = if place.fullscreen() {
        ShareLabel::ExitFullscreen
    } else {
        ShareLabel::Fullscreen
    };
    Some(ViewerView {
        server,
        sharer,
        title,
        waiting,
        status: status.map(|status| status.text(lang).to_owned()),
        volume: slider(
            model,
            Slider::ShareVolume,
            ShareLabel::VolumeSlider.text(lang),
        ),
        place,
        fullscreen_button: fullscreen_button.text(lang).to_owned(),
        window_button: place == ViewerPlace::Call,
        window_title: ShareText::WindowTitle(name.clone()).text(lang),
        reminder: place
            .window_open()
            .then(|| ShareText::OpenInWindow(name).text(lang)),
        window: model.prefs.viewer_window.clone(),
        lang,
    })
}

/// Salon vocal du partage regardé, et ce que sa vue d'appel en montre.
pub(super) type InCall = ((ServerId, ChannelId), CallShareView);

/// Partage regardé à placer dans la vue d'appel de son salon (F185), et
/// ce salon ; rien s'il n'y en a pas (rien de regardé, ou regardé dans sa
/// fenêtre à part). `covered` : la racine peint quelque chose par-dessus
/// la fenêtre principale ([`super::covers`]).
pub(super) fn in_call(
    model: &AppModel,
    viewer: Option<&ViewerView>,
    covered: bool,
) -> Option<InCall> {
    let place = model.share.place?;
    let stage = match model.share.viewer {
        ViewerPlace::Call if covered => ShareStage::Covered,
        ViewerPlace::Call => ShareStage::Video,
        ViewerPlace::Fullscreen(ViewerOrigin::Call) => ShareStage::Fullscreen,
        ViewerPlace::Window | ViewerPlace::Fullscreen(ViewerOrigin::Window) => return None,
    };
    let viewer = viewer?.clone();
    Some((place, CallShareView { stage, viewer }))
}

/// « Vous regardez le partage de {pseudo} », pour la barre d'appel hors
/// de la vue d'appel (F185), quand le partage n'est montré nulle part
/// ailleurs (sa fenêtre à part a son rappel, le plein écran se voit).
pub(super) fn watching(model: &AppModel, states: &dyn ServerStates) -> Option<String> {
    if model.share.viewer != ViewerPlace::Call {
        return None;
    }
    let sharer = model.share.watching.sharer()?;
    let (server, _) = model.share.place?;
    let state = states.state(server)?;
    Some(ShareText::Watching(nickname(state, sharer)).text(model.lang()))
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
                ShareLabel::Own(share.source).text(model.lang()).to_owned()
            } else {
                let name = nickname(state, share.user_id);
                ShareText::Sharing(name, share.source).text(model.lang())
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

//! Screen share on screen: projection of the share state (model)
//! and of the shares announced by the server (server state).

use disvoice_protocol::{ChannelId, Role, ShareAudio, VideoKind, ViewAudio};

use super::super::intent::Slider;
use super::super::model::share_viewer::{ViewerOrigin, ViewerPlace};
use super::super::model::watched::{WatchState, Watched};
use super::super::model::{AppModel, Outgoing, PickerStage};
use super::super::states::ServerStates;
use super::panels::slider;
use super::share_types::{
    PickerStageView, PickerView, SendingView, ShareButtonView, ShareItemView, ShareView,
    SourceItemView, ViewerSoundView, ViewerView,
};
use super::voice::nickname;
use super::{CallShareView, ShareStage};
use crate::i18n::{Lang, ShareLabel, ShareText};
use crate::media::{ShareSupport, SourceOption, SourceTitle, VideoId};
use crate::servers::ServerId;
use crate::state::ServerState;

/// Screen share, outside the channel list.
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
        viewers: viewers(model, states),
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

/// Permanent indicator of the outgoing share (F117), missing sound (F122), image
/// too heavy for the ceiling (F125).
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
    SourceItemView {
        index,
        title: match &source.title {
            SourceTitle::Screen(screen) => ShareText::Screen(*screen).text(lang),
            SourceTitle::Window(title) => title.clone(),
        },
        detail: format!("{kind}{}", process.unwrap_or_default()),
    }
}

fn viewers(model: &AppModel, states: &dyn ServerStates) -> Vec<ViewerView> {
    let videos = model.share.watched.iter();
    videos
        .filter_map(|watched| viewer(model, states, watched))
        .collect()
}

fn viewer(model: &AppModel, states: &dyn ServerStates, watched: &Watched) -> Option<ViewerView> {
    let (server, _) = model.share.place?;
    let state = states.state(server)?;
    let lang = model.lang();
    let video = watched.video;
    // None for a webcam. The model keeps only what its channel holds.
    let mut shares = state.shares().iter();
    let share = shares.find(|share| VideoId::share(share.user_id) == video);
    let name = nickname(state, video.user);
    let (title, window_title) = match video.kind {
        VideoKind::Share => (
            ShareText::SharedBy(share.map(|share| share.source), name.clone()).text(lang),
            ShareText::WindowTitle(name.clone()).text(lang),
        ),
        VideoKind::Webcam => (name.clone(), name.clone()),
    };
    let waiting = watched.state != WatchState::Viewing;
    let silent = share.is_some_and(|share| share.audio == ShareAudio::Silent);
    let status = if waiting {
        Some(ShareLabel::RequestingImage)
    } else {
        silent.then_some(ShareLabel::Silent)
    };
    let place = watched.place;
    let fullscreen_button = if place.fullscreen() {
        ShareLabel::ExitFullscreen
    } else {
        ShareLabel::Fullscreen
    };
    Some(ViewerView {
        server,
        video,
        title,
        waiting,
        status: status.map(|status| status.text(lang).to_owned()),
        sound: sound(model, watched),
        large: model.share.watched.large() == Some(video),
        slow: model.served_less(video, states),
        drawn: watched.drawn,
        place,
        fullscreen_button: fullscreen_button.text(lang).to_owned(),
        window_button: place == ViewerPlace::Call,
        window_title,
        reminder: place
            .window_open()
            .then(|| ShareText::OpenInWindow(name).text(lang)),
        window: model.prefs.viewer_window.clone(),
        lang,
    })
}

fn sound(model: &AppModel, watched: &Watched) -> Option<ViewerSoundView> {
    let video = watched.video;
    (video.kind == VideoKind::Share).then(|| ViewerSoundView {
        on: watched.sound == ViewAudio::On,
        volume: slider(
            model,
            Slider::ShareVolume(video.user),
            ShareLabel::VolumeSlider.text(model.lang()),
        ),
    })
}

/// Voice room of the watched videos, and what its call view shows of them.
pub(super) type InCall = ((ServerId, ChannelId), CallShareView);

/// Watched video to place in the call view of its room (F185), and
/// that room; nothing if there is none (nothing watched, or watched in
/// windows of their own). The call view draws one only: the large one, or the
/// last added. `covered`: the root paints something over the main window
/// ([`super::covers`]).
pub(super) fn in_call(model: &AppModel, viewers: &[ViewerView], covered: bool) -> Option<InCall> {
    let place = model.share.place?;
    let here = |viewer: &&ViewerView| !viewer.place.window_open();
    let large = viewers.iter().find(|viewer| viewer.large);
    let viewer = large.or_else(|| viewers.iter().rfind(here))?;
    let stage = match viewer.place {
        ViewerPlace::Call if covered => ShareStage::Covered,
        ViewerPlace::Call => ShareStage::Video,
        ViewerPlace::Fullscreen(ViewerOrigin::Call) => ShareStage::Fullscreen,
        ViewerPlace::Window | ViewerPlace::Fullscreen(ViewerOrigin::Window) => return None,
    };
    let viewer = viewer.clone();
    Some((place, CallShareView { stage, viewer }))
}

/// "You are watching {nickname}'s share", for the call bar outside
/// the call view (F185), when a share is shown nowhere
/// else (its own window has its reminder, fullscreen is visible); how many,
/// when there are several.
pub(super) fn watching(model: &AppModel, states: &dyn ServerStates) -> Option<String> {
    let mut hidden = model.share.watched.iter().filter(|watched| {
        watched.place == ViewerPlace::Call && watched.video.kind == VideoKind::Share
    });
    let first = hidden.next()?;
    let text = match hidden.count() {
        0 => {
            let (server, _) = model.share.place?;
            let state = states.state(server)?;
            ShareText::Watching(nickname(state, first.video.user))
        }
        others => ShareText::WatchingSeveral(others + 1),
    };
    Some(text.text(model.lang()))
}

/// Shares in progress in a voice channel (F120), with "Watch" in
/// its own voice and "Stop" for an admin (F124).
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
    // "Watch" only once the voice link is established: before,
    // the model would refuse the request.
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
            let video = VideoId::share(share.user_id);
            ShareItemView {
                video,
                label,
                silent: share.audio == ShareAudio::Silent,
                watching: here && model.share.watched.get(video).is_some(),
                can_watch: linked && !mine && model.share.can_watch,
                can_stop: state.role() == Role::Admin && !mine,
            }
        })
        .collect()
}

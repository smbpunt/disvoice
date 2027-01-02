//! Screen share on screen: projection of the share state (model)
//! and of the shares announced by the server (server state).

use disvoice_protocol::{ChannelId, ShareAudio, ShareSource, VideoKind, ViewAudio};

use super::super::intent::{
    Intent, LauncherIntent, LauncherTab, ShareIntent, Slider, VideoIntent, WebcamIntent,
};
use super::super::model::share_viewer::ViewerPlace;
use super::super::model::watched::{WatchState, Watched};
use super::super::model::webcam::Filming;
use super::super::model::{AppModel, Outgoing, SentSound};
use super::super::states::ServerStates;
use super::panels::slider;
use super::share_types::{
    SendingView, ShareButtonView, ShareItemView, ShareMenuRow, ShareView, ViewerFeed,
    ViewerSoundView, ViewerView,
};
use super::voice::nickname;
use super::{bubble, own_share};
use crate::i18n::{LauncherLabel, ShareLabel, ShareText, ViewerLabel, WebcamText};
use crate::media::{ShareSupport, VideoId};
use crate::servers::ServerId;
use crate::state::ServerState;
use crate::state::rights::MemberGesture;

/// Screen share, outside the channel list.
pub(super) fn view(model: &AppModel, states: &dyn ServerStates) -> ShareView {
    let in_voice = model.voice_place(states).is_some();
    ShareView {
        button: in_voice.then(|| button(model, states)),
        sending: sending(model, states),
        webcam: own_webcam(model),
        webcam_error: webcam_error(model, states),
        viewers: viewers(model, states),
    }
}

/// The one button (F448): it opens the launcher or, once something of mine is
/// shared, the menu to stop or add (F458).
fn button(model: &AppModel, states: &dyn ServerStates) -> ShareButtonView {
    let lang = model.lang();
    let text = |label: LauncherLabel| label.text(lang).to_owned();
    if model.shares_something() {
        return ShareButtonView {
            label: text(LauncherLabel::MenuButton),
            hint: text(LauncherLabel::MenuHint),
            intent: Some(Intent::Launcher(LauncherIntent::ToggleMenu)),
            menu: model.share.menu.then(|| menu(model, states)),
        };
    }
    let open = Intent::Launcher(LauncherIntent::Open(LauncherTab::Screens));
    let hint = match model.share.support {
        ShareSupport::Unavailable(reason) if !model.can_share_here() => {
            ShareText::Unavailable(reason).text(lang)
        }
        ShareSupport::Unavailable(_) | ShareSupport::Available => text(LauncherLabel::OpenHint),
    };
    ShareButtonView {
        label: text(LauncherLabel::OpenButton),
        hint,
        intent: model.can_share_here().then_some(open),
        menu: None,
    }
}

/// Only the useful rows (F458).
fn menu(model: &AppModel, states: &dyn ServerStates) -> Vec<ShareMenuRow> {
    let mut rows = Vec::new();
    let mut row = |label: LauncherLabel, intent| {
        rows.push(ShareMenuRow {
            label: label.text(model.lang()).to_owned(),
            intent,
        });
    };
    let sharing = model.share.outgoing.shared().map(|shared| shared.source);
    let stop = Intent::Share(ShareIntent::Stop);
    match sharing {
        Some(ShareSource::Screen | ShareSource::Unknown) => row(LauncherLabel::StopScreen, stop),
        Some(ShareSource::Window) => row(LauncherLabel::StopWindow, stop),
        None => {}
    }
    let filming = model.webcam.filming != Filming::Off;
    if filming {
        row(
            LauncherLabel::StopWebcam,
            Intent::Webcam(WebcamIntent::Stop),
        );
    }
    if model.change_tab(states).is_some() {
        let change = Intent::Launcher(LauncherIntent::Change);
        row(LauncherLabel::Change, change);
    }
    let open = |tab| Intent::Launcher(LauncherIntent::Open(tab));
    let possible = |tab| model.tab_block(tab, states).is_none();
    if !filming && possible(LauncherTab::Cameras) {
        row(LauncherLabel::AddWebcam, open(LauncherTab::Cameras));
    }
    if sharing.is_none() && possible(LauncherTab::Screens) {
        row(LauncherLabel::AddShare, open(LauncherTab::Screens));
    }
    rows
}

/// Permanent indication that my webcam is on.
fn own_webcam(model: &AppModel) -> Option<String> {
    let label = match model.webcam.filming {
        Filming::Off => return None,
        Filming::Announcing { .. } => LauncherLabel::WebcamStarting,
        Filming::Live { .. } => LauncherLabel::WebcamOn,
    };
    Some(label.text(model.lang()).to_owned())
}

/// The images of my webcam are too heavy for the server's ceiling (F473): on,
/// but seen by nobody.
fn webcam_error(model: &AppModel, states: &dyn ServerStates) -> Option<String> {
    let too_large = matches!(model.webcam.filming, Filming::Live { .. }) && model.webcam.too_large;
    let (server, _) = model.share.place.filter(|_| too_large)?;
    let cap = states.state(server)?.video_limits().webcam_bitrate.get();
    Some(WebcamText::TooLarge(cap).text(model.lang()))
}

/// Permanent indicator of the outgoing share (F117), missing sound (F122), image
/// too heavy for the ceiling (F125).
fn sending(model: &AppModel, states: &dyn ServerStates) -> Option<SendingView> {
    let (shared, live, too_large) = match &model.share.outgoing {
        Outgoing::Announcing(shared) => (shared, false, false),
        Outgoing::Live {
            shared, too_large, ..
        } => (shared, true, *too_large),
        Outgoing::Idle => return None,
    };
    let lang = model.lang();
    let label = if live {
        ShareLabel::Own(shared.source)
    } else {
        ShareLabel::Announcing
    };
    let cap = model
        .share
        .place
        .and_then(|(server, _)| states.state(server))
        .map(|state| state.share_max_bitrate().kbps());
    let silent = match shared.sound {
        SentSound::Sent if model.share_silenced() => Some(ShareLabel::SilentWhileWatching),
        SentSound::Sent => None,
        SentSound::LeftOut => Some(ShareLabel::Silent),
        SentSound::NotCaptured => Some(ShareLabel::SilentSource),
    };
    let error = too_large.then(|| ShareText::TooLarge(cap.map(|kbps| kbps / 1000)).text(lang));
    Some(SendingView {
        label: label.text(lang).to_owned(),
        live,
        silent: silent.map(|label| label.text(lang).to_owned()),
        error,
    })
}

fn viewers(model: &AppModel, states: &dyn ServerStates) -> Vec<ViewerView> {
    let videos = model.share.watched.iter();
    let mut viewers: Vec<_> = videos
        .filter_map(|watched| viewer(model, states, watched))
        .collect();
    bubble::attach(model, &mut viewers);
    viewers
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
    Some(ViewerView {
        server,
        video,
        feed: ViewerFeed::Received,
        title,
        waiting,
        status: status.map(|status| status.text(lang).to_owned()),
        watchers: share.and_then(|share| own_share::watchers(model, state, share.user_id)),
        sound: sound(model, watched),
        large: model.share.watched.large() == Some(video),
        slow: model.served_less(video, states),
        drawn: watched.drawn,
        place,
        bubble: None,
        fullscreen_button: fullscreen_label(place).text(lang).to_owned(),
        window_title,
        reminder: place.window_open().then(|| match video.kind {
            VideoKind::Share => ShareText::OpenInWindow(name).text(lang),
            VideoKind::Webcam => WebcamText::OpenInWindow(name).text(lang),
        }),
        window: model.prefs.viewer_windows.of(video.kind).cloned(),
        lang,
    })
}

fn fullscreen_label(place: ViewerPlace) -> ShareLabel {
    if place.fullscreen() {
        ShareLabel::ExitFullscreen
    } else {
        ShareLabel::Fullscreen
    }
}

fn sound(model: &AppModel, watched: &Watched) -> Option<ViewerSoundView> {
    let video = watched.video;
    let on = watched.sound == ViewAudio::On;
    let button = if on {
        ViewerLabel::MuteShare
    } else {
        ViewerLabel::UnmuteShare
    };
    (video.kind == VideoKind::Share).then(|| ViewerSoundView {
        on,
        button: button.text(model.lang()).to_owned(),
        volume: slider(
            model,
            Slider::ShareVolume(video.user),
            ShareLabel::VolumeSlider.text(model.lang()),
        ),
    })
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
    let sent = here && model.share.outgoing.live().is_some();
    let sent = sent.then_some(model.share.own);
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
                can_stop: state.may_on(share.user_id, MemberGesture::StopShare),
                own: sent.filter(|_| mine),
                watchers: own_share::watchers(model, state, share.user_id),
            }
        })
        .collect()
}

/// "Watch all" (F461) under the shares of a voice channel: only where there
/// are several to watch, and one at least is not watched yet.
pub(super) fn watch_all(items: &[ShareItemView]) -> Option<Intent> {
    let several = items.iter().filter(|share| share.can_watch).count() > 1;
    let left = |share: &ShareItemView| share.can_watch && !share.watching;
    (several && items.iter().any(left)).then_some(Intent::Video(VideoIntent::WatchAll))
}

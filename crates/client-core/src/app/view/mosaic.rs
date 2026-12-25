//! Videos watched in the call view (F185, F461, F462): one tile each, all the
//! same size or one large, with its name, its buttons and what a click on it
//! does. Where the tiles go is the rule of [`super::super::model::mosaic`].

use disvoice_protocol::{ChannelId, VideoKind};

use super::{ViewerFeed, ViewerView};
use crate::app::intent::VideoIntent;
use crate::app::model::AppModel;
use crate::app::model::mosaic::MosaicShape;
use crate::app::model::share_viewer::{ViewerOrigin, ViewerPlace};
use crate::i18n::{ViewerLabel, WebcamLabel};
use crate::servers::ServerId;

/// What takes the place of the avatars.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MosaicView {
    /// One tile per video watched, in the order they were added; none when
    /// there is only [`Self::mine`].
    pub tiles: Vec<TileView>,
    /// My own share (F459), which does not count among them.
    pub mine: Option<TileView>,
    /// What to give to [`crate::app::mosaic_layout`]: `shares` are the tiles.
    pub shape: MosaicShape,
}

/// Tile of a video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileView {
    /// What the tile shows.
    pub stage: TileStage,
    /// The video: title, state, sound.
    pub viewer: ViewerView,
    /// Its name stays in sight: there are several. Otherwise it comes with
    /// the buttons, nothing over the picture.
    pub named: bool,
    /// What a click on the picture does: large, or back to the grid (F462), a
    /// webcam to its place (F479); nothing for a share alone, for mine or in
    /// fullscreen.
    pub click: Option<VideoIntent>,
    /// Its buttons, in order.
    pub buttons: Vec<VideoButtonView>,
}

/// What a tile shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileStage {
    /// The image.
    Video,
    /// The image is fullscreen (F154): a reminder in its place.
    Fullscreen,
    /// A blocking window, a panel or the source picker covers
    /// the main window: the image's place stays empty (F467).
    Covered,
}

/// Button of a video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoButtonView {
    /// Which one, for its icon.
    pub button: VideoButton,
    /// Its label, or its tooltip when only its icon is drawn (F263).
    pub label: String,
    /// What it does; `None`: drawn, inactive.
    pub intent: Option<VideoIntent>,
}

/// Buttons of a video in the call view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VideoButton {
    /// Its sound is on: cuts it (F463).
    Mute,
    /// Its sound is off: turns it on (F463).
    Unmute,
    /// Shows it large (F462).
    Enlarge,
    /// All the same size again (F462).
    Grid,
    /// Fullscreen (F154).
    Fullscreen,
    /// Leaves fullscreen.
    ExitFullscreen,
    /// In a window of its own (F154).
    OpenWindow,
    /// Not watched any more (F461).
    Stop,
    /// My own share, or a webcam, is not shown any more (F459, F478).
    Hide,
}

/// Voice room of the watched videos, and what its call view shows of them.
pub(super) type InCall = ((ServerId, ChannelId), MosaicView);

/// The watched videos to place in the call view of their room (F185, F461),
/// and that room; nothing if there are none (nothing watched, or watched in
/// windows of their own). `covered`: the root paints something over the main
/// window ([`super::covers`]). A webcam has a tile only when it is the large
/// one; otherwise its place is that of its owner. `own`: my share, beside them
/// (F459).
pub(super) fn in_call(
    model: &AppModel,
    (viewers, own): (&[ViewerView], Option<&ViewerView>),
    covered: bool,
) -> Option<InCall> {
    let place = model.share.place?;
    let shown = viewers.iter().filter_map(|viewer| {
        let kind = viewer.video.kind == VideoKind::Share || viewer.large;
        stage(viewer.place, covered)
            .filter(|_| kind)
            .map(|stage| (stage, viewer))
    });
    let shown: Vec<_> = shown.collect();
    if shown.is_empty() && own.is_none() {
        return None;
    }
    let several = Several {
        watched: shown.len() > 1,
        pictures: shown.len() + usize::from(own.is_some()) > 1,
    };
    let shape = MosaicShape {
        shares: shown.len(),
        large: shown.iter().position(|(_, viewer)| viewer.large),
        mine: own.is_some(),
    };
    let tiles = shown.into_iter();
    let tiles = tiles.map(|(stage, viewer)| tile(stage, viewer, several));
    let tiles = tiles.collect();
    let mine = own.and_then(|own| Some(own_tile(stage(own.place, covered)?, own, several)));
    Some((place, MosaicView { tiles, mine, shape }))
}

/// Are there several of them in the call view?
#[derive(Clone, Copy)]
struct Several {
    /// Videos watched.
    watched: bool,
    /// Pictures, my own share included.
    pictures: bool,
}

/// My own share: it can only be hidden (F459).
fn own_tile(stage: TileStage, own: &ViewerView, several: Several) -> TileView {
    TileView {
        stage,
        viewer: own.clone(),
        named: several.pictures,
        click: None,
        buttons: vec![hide_button(
            ViewerLabel::HideOwn.text(own.lang),
            VideoIntent::ToggleOwnShare,
        )],
    }
}

fn hide_button(label: &str, intent: VideoIntent) -> VideoButtonView {
    VideoButtonView {
        button: VideoButton::Hide,
        label: label.to_owned(),
        intent: Some(intent),
    }
}

/// A webcam at the place of its owner's photo, whose name is beside it (F478).
/// `None`: it is shown elsewhere.
pub(super) fn seat_tile(viewer: &ViewerView, covered: bool) -> Option<TileView> {
    let stage = stage(viewer.place, covered).filter(|_| viewer.seated())?;
    let reach = match viewer.feed {
        ViewerFeed::Received => Reach::Everywhere,
        ViewerFeed::Own => Reach::HereOnly,
    };
    Some(small_webcam(stage, viewer, reach))
}

/// Where a small webcam can be taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reach {
    /// Large, fullscreen or in a window of its own (F479).
    Everywhere,
    /// It can only be hidden there.
    HereOnly,
}

/// A small webcam, whose owner is named beside it.
pub(super) fn small_webcam(stage: TileStage, viewer: &ViewerView, reach: Reach) -> TileView {
    let resizes = reach == Reach::Everywhere && viewer.place == ViewerPlace::Call;
    TileView {
        stage,
        viewer: viewer.clone(),
        named: false,
        click: resizes.then_some(VideoIntent::ToggleLarge(viewer.video)),
        buttons: match reach {
            Reach::Everywhere => buttons(viewer, resizes),
            Reach::HereOnly => vec![stop_button(viewer)],
        },
    }
}

/// "Stop watching"; a webcam, shown without being asked for, is hidden (F478).
fn stop_button(viewer: &ViewerView) -> VideoButtonView {
    let stop = VideoIntent::StopWatching(viewer.video);
    match viewer.video.kind {
        VideoKind::Share => VideoButtonView {
            button: VideoButton::Stop,
            label: ViewerLabel::StopWatching.text(viewer.lang).to_owned(),
            intent: Some(stop),
        },
        VideoKind::Webcam => hide_button(WebcamLabel::Hide.text(viewer.lang), stop),
    }
}

/// What the tile of a video watched there shows; `None`: it has none, its
/// window has it.
fn stage(place: ViewerPlace, covered: bool) -> Option<TileStage> {
    match place {
        ViewerPlace::Call if covered => Some(TileStage::Covered),
        ViewerPlace::Call => Some(TileStage::Video),
        ViewerPlace::Fullscreen(ViewerOrigin::Call) => Some(TileStage::Fullscreen),
        ViewerPlace::Window | ViewerPlace::Fullscreen(ViewerOrigin::Window) => None,
    }
}

fn tile(stage: TileStage, viewer: &ViewerView, several: Several) -> TileView {
    // A webcam alone goes back to its owner's place (F479).
    let resizes = several.watched || viewer.video.kind == VideoKind::Webcam;
    let resizes = resizes && viewer.place == ViewerPlace::Call;
    TileView {
        stage,
        viewer: viewer.clone(),
        named: several.pictures,
        click: resizes.then_some(VideoIntent::ToggleLarge(viewer.video)),
        buttons: buttons(viewer, resizes),
    }
}

/// Buttons of a tile: its sound, its size among the others (`resizes`),
/// "Fullscreen", "Open in a window", inactive in fullscreen (F154), and "Stop
/// watching" or "Hide".
fn buttons(viewer: &ViewerView, resizes: bool) -> Vec<VideoButtonView> {
    let (video, lang) = (viewer.video, viewer.lang);
    let button = |button, label: &str, intent| VideoButtonView {
        button,
        label: label.to_owned(),
        intent,
    };
    let sound = viewer.sound.as_ref().map(|sound| {
        let kind = if sound.on {
            VideoButton::Mute
        } else {
            VideoButton::Unmute
        };
        button(kind, &sound.button, Some(VideoIntent::ToggleSound(video)))
    });
    let size = resizes.then(|| {
        let (kind, label) = if viewer.large {
            (VideoButton::Grid, ViewerLabel::BackToGrid)
        } else {
            (VideoButton::Enlarge, ViewerLabel::Enlarge)
        };
        let intent = VideoIntent::ToggleLarge(video);
        button(kind, label.text(lang), Some(intent))
    });
    let full = if viewer.place.fullscreen() {
        VideoButton::ExitFullscreen
    } else {
        VideoButton::Fullscreen
    };
    let window = (viewer.place == ViewerPlace::Call).then_some(VideoIntent::OpenWindow(video));
    let always = [
        button(
            full,
            &viewer.fullscreen_button,
            Some(VideoIntent::ToggleFullscreen(video)),
        ),
        button(
            VideoButton::OpenWindow,
            ViewerLabel::OpenInWindow.text(lang),
            window,
        ),
        stop_button(viewer),
    ];
    sound.into_iter().chain(size).chain(always).collect()
}

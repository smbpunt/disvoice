//! What is received of the watched videos (F463, F465 to F468), pure logic:
//! the only rule of the client that says, for each, whether it comes in full,
//! light or paused, and whether its sound is heard. The model gives it what
//! it knows ([`Scene`]), and turns the answer into the list of views asked of
//! the server and the shares given to the audio chain. The voices never go
//! through here: no fullscreen can cut them. The YouTube player has its own
//! rule on the same scene ([`player_hidden`], F533).

mod player;

use disvoice_protocol::{VideoKind, ViewAudio, ViewVersion};

use super::model::share_viewer::ViewerPlace;
use crate::desktop::WindowSeen;
use crate::media::VideoId;
use crate::media::views::WantedVideo;
pub(crate) use player::{PlayerCarrier, PlayerScene, player_hidden};
pub use player::{PlayerHidden, PlayerRoom};

/// What the main window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MainView {
    /// The call view, even under a panel or a small window (F467).
    Call,
    /// Anything else: a chat, the home, the settings page.
    Elsewhere,
}

/// Widths around which a webcam changes version (F468), in physical pixels:
/// between the two, it keeps the one it has.
const SMALL_BELOW: f32 = 576.0;
const LARGE_ABOVE: f32 = 704.0;

/// Where the first width of a video falls, without a version to keep.
const FIRST_LARGE: f32 = 640.0;

/// Size at which a video is drawn, as far as its version depends on it (F468).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DrawnSize {
    /// The light version is enough.
    Small,
    /// Worth the full version.
    Large,
}

impl DrawnSize {
    /// Size to report for a video drawn `width` physical pixels wide, `known`
    /// being the one the model has: nothing as long as no threshold is
    /// crossed.
    pub fn crossed(known: Option<Self>, width: f32) -> Option<Self> {
        let now = match known {
            Some(Self::Small) if width > LARGE_ABOVE => Self::Large,
            Some(Self::Large) if width < SMALL_BELOW => Self::Small,
            Some(kept) => kept,
            None if width < FIRST_LARGE => Self::Small,
            None => Self::Large,
        };
        (known != Some(now)).then_some(now)
    }
}

/// What a video is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Frame {
    /// Its own place, tile or window.
    Own,
    /// A bubble over the share of the same person (F482): always small.
    Bubble,
}

/// A watched video, and what its version and its sound depend on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub(crate) video: VideoId,
    /// Where it is watched; a bubble, where the share that carries it is.
    pub(crate) place: ViewerPlace,
    pub(crate) frame: Frame,
    /// Window of that place: the fullscreen one if it is open. Without effect
    /// in the call view.
    pub(crate) window: WindowSeen,
    /// `None` before it is drawn.
    pub(crate) size: Option<DrawnSize>,
    /// Sound chosen by the user (F463).
    pub(crate) sound: ViewAudio,
}

/// Everything the rule depends on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Scene {
    pub(crate) main_window: WindowSeen,
    pub(crate) main_view: MainView,
    /// Video of the call view shown large, the others small (F462).
    pub(crate) large: Option<VideoId>,
    pub(crate) videos: Vec<Candidate>,
}

/// What becomes of a watched video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Planned {
    /// What to ask of the server; its sound is heard only if it is asked for.
    pub(crate) wanted: WantedVideo,
    /// Can it be drawn somewhere? Otherwise its pictures are not prepared for
    /// the screen.
    pub(crate) drawn: bool,
}

/// How a video is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shown {
    Large,
    Small,
    /// On no screen, without a fullscreen being the cause (F467).
    Away,
    /// Hidden by a fullscreen (F465).
    Covered,
}

/// The rule, for each video of the scene.
pub(crate) fn plan(scene: &Scene) -> Vec<Planned> {
    let videos = scene.videos.iter();
    videos
        .map(|candidate| planned(candidate, shown(scene, candidate)))
        .collect()
}

/// Is a watched share in sight? The screen then stays on (F489). Neither the
/// webcams nor my own share, which is not watched, keep it so.
pub(crate) fn share_in_sight(plan: &[Planned]) -> bool {
    let mut videos = plan.iter();
    videos.any(|planned| planned.drawn && planned.wanted.video.kind == VideoKind::Share)
}

fn planned(candidate: &Candidate, shown: Shown) -> Planned {
    let kind = candidate.video.kind;
    let version = match (shown, kind) {
        (Shown::Large, _) => ViewVersion::Full,
        (Shown::Small, _) | (Shown::Away, VideoKind::Share) => ViewVersion::Light,
        (Shown::Away, VideoKind::Webcam) | (Shown::Covered, _) => ViewVersion::Paused,
    };
    let audio = match (kind, version) {
        (VideoKind::Webcam, _) | (_, ViewVersion::Paused) => ViewAudio::Off,
        (VideoKind::Share, ViewVersion::Full | ViewVersion::Light) => candidate.sound,
    };
    let wanted = WantedVideo {
        video: candidate.video,
        version,
        audio,
    };
    Planned {
        wanted,
        drawn: matches!(shown, Shown::Large | Shown::Small),
    }
}

fn shown(scene: &Scene, candidate: &Candidate) -> Shown {
    let (window, there) = match candidate.place {
        ViewerPlace::Call => (scene.main_window, scene.main_view == MainView::Call),
        ViewerPlace::Window | ViewerPlace::Fullscreen(_) => (candidate.window, true),
    };
    match window {
        WindowSeen::Covered => Shown::Covered,
        WindowSeen::Reduced => Shown::Away,
        WindowSeen::Visible if !there => Shown::Away,
        WindowSeen::Visible if is_large(scene, candidate) => Shown::Large,
        WindowSeen::Visible => Shown::Small,
    }
}

/// Worth the full version, on screen (F468): a share alone in the call view,
/// shown large or in a window of its own; a webcam according to its width,
/// guessed from its place until it is drawn, and never in a bubble.
fn is_large(scene: &Scene, candidate: &Candidate) -> bool {
    if candidate.frame == Frame::Bubble {
        return false;
    }
    let in_front = match (candidate.place, scene.large) {
        (ViewerPlace::Window | ViewerPlace::Fullscreen(_), _) => true,
        (ViewerPlace::Call, Some(large)) => large == candidate.video,
        (ViewerPlace::Call, None) => candidate.video.kind == VideoKind::Share && alone(scene),
    };
    match (candidate.video.kind, candidate.size) {
        (VideoKind::Webcam, Some(size)) => size == DrawnSize::Large,
        (VideoKind::Webcam, None) | (VideoKind::Share, _) => in_front,
    }
}

/// Only one share in the call view? One in fullscreen keeps its place there.
fn alone(scene: &Scene) -> bool {
    let shares = scene.videos.iter().filter(|candidate| {
        candidate.video.kind == VideoKind::Share && !candidate.place.window_open()
    });
    shares.count() == 1
}

#[cfg(test)]
mod tests;

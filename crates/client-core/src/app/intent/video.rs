//! Actions on the videos of the others, shares and webcams (F461 to F468):
//! each names its video.

use disvoice_protocol::UserId;

use crate::app::model::bubble::BubblePlace;
use crate::app::video_plan::DrawnSize;
use crate::app::window_follow::WindowOf;
use crate::desktop::WindowLook;
use crate::media::VideoId;

/// User action on the videos one watches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VideoIntent {
    /// "Watch": adds this video to those one watches (F461). A webcam is
    /// watched without it: shows one that was hidden, or tries again one that
    /// could not be shown (F478).
    Watch(VideoId),
    /// "Watch all": adds every share in progress in one's voice channel
    /// (F461).
    WatchAll,
    /// Takes this video away; the others stay. A webcam, mine included, stays
    /// hidden until the channel is left (F478).
    StopWatching(VideoId),
    /// "Hide the webcams" of the others, those turned on later included
    /// (F478).
    HideWebcams,
    /// "Show the webcams" of the others.
    ShowWebcams,
    /// Turns the sound of this share on or off, for me (F463).
    ToggleSound(VideoId),
    /// Shows this video of the call view large, the others small, or goes back
    /// to the grid, a webcam to its owner's place, if it already is (F462,
    /// F479).
    ToggleLarge(VideoId),
    /// Webcam over the share of this person dragged to another place of the
    /// picture, for me alone (F482).
    MoveBubble(UserId, BubblePlace),
    /// "Open in a window": this video goes into its separate window (F154).
    OpenWindow(VideoId),
    /// "Bring back", or separate window closed by the system: the video
    /// returns to the call view, still watched (F154, F185).
    BringBack(VideoId),
    /// Switches this video to fullscreen, or back.
    ToggleFullscreen(VideoId),
    /// "Hide" my own share in the call, or "Show" it again (F459): it goes on
    /// for the others.
    ToggleOwnShare,
    /// Leaves fullscreen (Escape, window closed): back to the call view or to
    /// the separate window.
    ExitFullscreen(VideoId),
    /// This video is now drawn at this size: a report of the drawing, sent
    /// only when [`DrawnSize::crossed`] gives one (F468).
    Drawn(VideoId, DrawnSize),
    /// What the system now shows of this window, or `None` once it is closed:
    /// a report, sent only when [`WindowReports`] gives one (F465, F467).
    ///
    /// [`WindowReports`]: crate::app::WindowReports
    Window(WindowOf, Option<WindowLook>),
}

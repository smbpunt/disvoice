//! Where each video is watched (F120, F154, F185, F464): call view of the
//! main window, separate window, fullscreen, and kept place of the
//! separate window. The interface opens and closes its windows from this state.

use super::super::command::Command;
use super::super::intent::{Intent, Slider, VideoIntent};
use super::super::states::ServerStates;
use super::super::viewer_window::WindowPlacement;
use super::super::window_follow::WindowOf;
use super::AppModel;
use super::watched::WatchState;
use crate::media::VideoId;

/// Where a video is watched. Its image is shown in a single place at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewerPlace {
    /// In the main window's call view, in place of the
    /// avatars (F185). Outside the call view, it continues without an image.
    #[default]
    Call,
    /// In its own separate window: the main window only has the
    /// reminder.
    Window,
    /// Fullscreen, in a window of its own; Esc goes back to where it
    /// came from.
    Fullscreen(ViewerOrigin),
}

/// What the video goes back to on leaving fullscreen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewerOrigin {
    /// The main window's call view.
    Call,
    /// Its separate window, left open behind fullscreen.
    Window,
}

/// Move of a video from one place to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewerMove {
    /// From the call view to a window of its own.
    OpenWindow,
    /// From its window back to the call view.
    BringBack,
    /// To fullscreen, or back from it.
    ToggleFullscreen,
    /// Back from fullscreen only.
    ExitFullscreen,
}

impl ViewerPlace {
    /// Is the separate window open (showing the image, or left
    /// behind fullscreen)? The main window then no longer has
    /// the image, but the reminder.
    pub fn window_open(self) -> bool {
        matches!(self, Self::Window | Self::Fullscreen(ViewerOrigin::Window))
    }

    /// Is fullscreen open?
    pub fn fullscreen(self) -> bool {
        matches!(self, Self::Fullscreen(_))
    }

    /// Place after a user action on a watched video.
    /// The window opens as soon as requested; fullscreen waits for the image
    /// (`viewing`).
    pub(super) fn after(self, action: ViewerMove, viewing: bool) -> Self {
        match action {
            ViewerMove::OpenWindow => match self {
                Self::Call => Self::Window,
                place => place,
            },
            ViewerMove::BringBack => match self {
                Self::Window => Self::Call,
                // Window closed behind fullscreen: Esc will lead to
                // the call view.
                Self::Fullscreen(ViewerOrigin::Window) => Self::Fullscreen(ViewerOrigin::Call),
                place => place,
            },
            ViewerMove::ToggleFullscreen => match self {
                Self::Call if viewing => Self::Fullscreen(ViewerOrigin::Call),
                Self::Window if viewing => Self::Fullscreen(ViewerOrigin::Window),
                Self::Fullscreen(origin) => origin.into(),
                place => place,
            },
            ViewerMove::ExitFullscreen => match self {
                Self::Fullscreen(origin) => origin.into(),
                place => place,
            },
        }
    }
}

impl From<ViewerOrigin> for ViewerPlace {
    fn from(origin: ViewerOrigin) -> Self {
        match origin {
            ViewerOrigin::Call => Self::Call,
            ViewerOrigin::Window => Self::Window,
        }
    }
}

impl AppModel {
    /// Fullscreen, separate window, "Bring back" (F154), for this video alone.
    /// One that comes back to the call view ("Bring back", closing of its
    /// window by the system, exit from fullscreen started from the call view)
    /// brings it back on screen, like "Watch" (F185); except under a blocking
    /// window that refuses this screen change (like "Back to
    /// the call" of the call bar): the screen does not change, and the call
    /// bar says the share is watched.
    pub(super) fn move_viewer(
        &mut self,
        video: VideoId,
        action: ViewerMove,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(watched) = self.share.watched.get(video) else {
            return Vec::new();
        };
        let before = watched.place;
        let after = before.after(action, watched.state == WatchState::Viewing);
        self.share.watched.move_to(video, after);
        if before.fullscreen() && !after.fullscreen() {
            let under = match after {
                ViewerPlace::Window => WindowOf::Separate(video),
                ViewerPlace::Call | ViewerPlace::Fullscreen(_) => WindowOf::Main,
            };
            let now = self.storage.clock.now();
            let left = WindowOf::Fullscreen(video);
            self.share.follow.windows.uncover(under, left, now);
        }
        let back = before != ViewerPlace::Call && after == ViewerPlace::Call;
        if back && self.accepts(&Intent::OpenCall) {
            self.open_call(states)
        } else {
            Vec::new()
        }
    }

    /// The separate window of this video moved or changed size: its place is
    /// remembered, without writing or changing the screen; it will be kept on
    /// the window's closing (F154).
    pub(super) fn place_viewer_window(
        &mut self,
        video: VideoId,
        placement: WindowPlacement,
    ) -> Vec<Command> {
        if let Some(watched) = self.share.watched.get_mut(video)
            && watched.place.window_open()
        {
            watched.moved = Some(placement);
        }
        Vec::new()
    }

    /// Separate windows closed ("Bring back", by the system, end of
    /// watching): the last place of each kind of video is kept, for the next
    /// opening and the next launch, in a single write.
    pub(super) fn keep_window_place(&mut self) -> Vec<Command> {
        let before = self.prefs.viewer_windows.clone();
        for (kind, placement) in self.share.watched.closed_windows() {
            self.prefs.viewer_windows.keep(kind, placement);
        }
        if let Some(placement) = self.playback.closed_window() {
            self.prefs.viewer_windows.player = Some(placement);
        }
        if self.prefs.viewer_windows == before {
            return Vec::new();
        }
        vec![Command::SaveAudio(Box::new(self.prefs.clone()))]
    }
}

/// Action coming from the separate window of a video or fullscreen: it goes
/// through whatever is open in the main window, otherwise the model's
/// state and the open windows would diverge (window closed by the
/// system under a popup, for example).
pub(super) fn from_viewer_windows(intent: &Intent) -> bool {
    matches!(
        intent,
        Intent::PlaceViewerWindow(..)
            | Intent::Video(
                VideoIntent::ToggleFullscreen(_)
                    | VideoIntent::ExitFullscreen(_)
                    | VideoIntent::BringBack(_)
                    | VideoIntent::ToggleSound(_)
                    | VideoIntent::StopWatching(_)
                    | VideoIntent::MoveBubble(..)
            )
            | Intent::Slide(Slider::ShareVolume(_), _)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [ViewerPlace; 4] = [
        ViewerPlace::Call,
        ViewerPlace::Window,
        ViewerPlace::Fullscreen(ViewerOrigin::Call),
        ViewerPlace::Fullscreen(ViewerOrigin::Window),
    ];

    /// Image requested, not yet accepted: the window opens, not
    /// fullscreen.
    #[test]
    fn the_window_opens_before_the_picture_comes() {
        let place = ViewerPlace::Call.after(ViewerMove::OpenWindow, false);
        assert_eq!(place, ViewerPlace::Window);
        assert_eq!(
            place.after(ViewerMove::ToggleFullscreen, false),
            ViewerPlace::Window
        );
    }

    #[test]
    fn window_and_fullscreen_flags() {
        let open: Vec<_> = ALL.iter().map(|place| place.window_open()).collect();
        assert_eq!(open, [false, true, false, true]);
        let full: Vec<_> = ALL.iter().map(|place| place.fullscreen()).collect();
        assert_eq!(full, [false, false, true, true]);
    }
}

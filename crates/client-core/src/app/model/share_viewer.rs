//! Where the share is watched (F120, F154, F185): call view of the
//! main window, separate window, fullscreen, and kept place of the
//! separate window. The interface opens and closes its windows from this state.

use disvoice_protocol::UserId;

use super::super::command::Command;
use super::super::intent::{Intent, ShareIntent, Slider};
use super::super::states::ServerStates;
use super::super::viewer_window::WindowPlacement;
use super::{AppModel, Watching};

/// Where the share is watched. A single decoded image, shown in a single
/// place at a time.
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

/// What the share goes back to on leaving fullscreen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewerOrigin {
    /// The main window's call view.
    Call,
    /// The share window, left open behind fullscreen.
    Window,
}

impl ViewerPlace {
    /// Is the share window open (showing the image, or left
    /// behind fullscreen)? The main window then no longer has
    /// the image, but the reminder.
    pub fn window_open(self) -> bool {
        matches!(self, Self::Window | Self::Fullscreen(ViewerOrigin::Window))
    }

    /// Is fullscreen open?
    pub fn fullscreen(self) -> bool {
        matches!(self, Self::Fullscreen(_))
    }

    /// Place after a user action on the watched share.
    /// The window opens as soon as requested; fullscreen waits for the image.
    fn after(self, action: ShareIntent, watching: Watching) -> Self {
        let viewing = matches!(watching, Watching::Viewing { .. });
        match action {
            ShareIntent::OpenWindow => match self {
                Self::Call if watching.sharer().is_some() => Self::Window,
                place => place,
            },
            ShareIntent::BringBack => match self {
                Self::Window => Self::Call,
                // Window closed behind fullscreen: Esc will lead to
                // the call view.
                Self::Fullscreen(ViewerOrigin::Window) => Self::Fullscreen(ViewerOrigin::Call),
                place => place,
            },
            ShareIntent::ToggleFullscreen => match self {
                Self::Call if viewing => Self::Fullscreen(ViewerOrigin::Call),
                Self::Window if viewing => Self::Fullscreen(ViewerOrigin::Window),
                Self::Fullscreen(origin) => origin.into(),
                place => place,
            },
            ShareIntent::ExitFullscreen => match self {
                Self::Fullscreen(origin) => origin.into(),
                place => place,
            },
            ShareIntent::Open
            | ShareIntent::Pick(_)
            | ShareIntent::OpenSystemPicker
            | ShareIntent::ToggleDefinition
            | ShareIntent::ToggleSmoothness
            | ShareIntent::CancelPicker
            | ShareIntent::Stop
            | ShareIntent::Watch(_)
            | ShareIntent::StopWatching
            | ShareIntent::StopOther(_) => self,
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
    /// Fullscreen, separate window, "Bring back" (F154). The share that
    /// comes back to the call view ("Bring back", closing of its window
    /// by the system, exit from fullscreen started from the call view)
    /// brings it back on screen, like "Watch" (F185); except under a blocking
    /// window that refuses this screen change (like "Back to
    /// the call" of the call bar): the screen does not change, and the call
    /// bar says the share is watched.
    pub(super) fn move_viewer(
        &mut self,
        action: ShareIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let before = self.share.viewer;
        self.share.viewer = before.after(action, self.share.watching);
        let back = before != ViewerPlace::Call && self.share.viewer == ViewerPlace::Call;
        if back && self.accepts(&Intent::OpenCall) {
            self.open_call(states)
        } else {
            Vec::new()
        }
    }

    /// "Watch" (F120, F185): the share is displayed in place of the
    /// avatars, and the call view of its room comes on screen (from the
    /// room's chat, for example). Watched in its separate window, it stays
    /// there, and the screen does not change.
    pub(super) fn watch_in_call(
        &mut self,
        sharer: UserId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let mut commands = self.watch(sharer, states);
        if self.share.watching.sharer() == Some(sharer) && self.share.viewer == ViewerPlace::Call {
            commands.extend(self.open_call(states));
        }
        commands
    }

    /// The share window moved or changed size: its place is
    /// remembered, without writing or changing the screen; it will be kept on
    /// the window's closing (F154).
    pub(super) fn place_viewer_window(&mut self, placement: WindowPlacement) -> Vec<Command> {
        self.share.window_moved = Some(placement);
        Vec::new()
    }

    /// Share window closed ("Bring back", by the system, end of
    /// watching): its last place is kept, for the next opening
    /// and the next launch, in a single write.
    pub(super) fn keep_window_place(&mut self) -> Vec<Command> {
        if self.share.viewer.window_open() {
            return Vec::new();
        }
        let Some(placement) = self.share.window_moved.take() else {
            return Vec::new();
        };
        if self.prefs.viewer_window.as_ref() == Some(&placement) {
            return Vec::new();
        }
        self.prefs.viewer_window = Some(placement);
        vec![Command::SaveAudio(Box::new(self.prefs.clone()))]
    }
}

/// Action coming from the share window or fullscreen: it goes through
/// whatever is open in the main window, otherwise the model's
/// state and the open windows would diverge (window closed by the
/// system under a popup, for example).
pub(super) fn from_viewer_windows(intent: &Intent) -> bool {
    matches!(
        intent,
        Intent::PlaceViewerWindow(_)
            | Intent::Share(
                ShareIntent::ToggleFullscreen
                    | ShareIntent::ExitFullscreen
                    | ShareIntent::BringBack
                    | ShareIntent::StopWatching
            )
            | Intent::Slide(Slider::ShareVolume, _)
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

    /// Nothing watched: no action leaves the call view.
    #[test]
    fn nothing_moves_without_a_watched_share() {
        for action in [
            ShareIntent::OpenWindow,
            ShareIntent::ToggleFullscreen,
            ShareIntent::BringBack,
        ] {
            assert_eq!(
                ViewerPlace::Call.after(action, Watching::None),
                ViewerPlace::Call
            );
        }
    }

    /// Image requested, not yet accepted: the window opens, not
    /// fullscreen.
    #[test]
    fn the_window_opens_before_the_picture_comes() {
        let requested = Watching::Requested {
            sharer: UserId::new(2).unwrap(),
            previous: None,
        };
        let place = ViewerPlace::Call.after(ShareIntent::OpenWindow, requested);
        assert_eq!(place, ViewerPlace::Window);
        assert_eq!(
            place.after(ShareIntent::ToggleFullscreen, requested),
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

    /// Another action on the share does not move the image.
    #[test]
    fn other_actions_keep_the_place() {
        for place in ALL {
            let viewing = Watching::Viewing {
                sharer: UserId::new(2).unwrap(),
            };
            assert_eq!(place.after(ShareIntent::Open, viewing), place);
        }
    }
}

//! The window that carries the player (F535): the main one, one of its own, or
//! the one that fills a screen. The player never passes from one to another: it
//! is closed in the first, and another opens in the second where the others
//! are, as for a latecomer. Nothing of the passage is a gesture for everyone.

use super::super::super::command::Command;
use super::super::super::intent::{Intent, PlaybackIntent, Slider};
use super::super::super::states::ServerStates;
use super::super::super::video_plan::PlayerCarrier;
use super::super::super::viewer_window::WindowPlacement;
use super::super::super::window_follow::WindowOf;
use super::super::AppModel;
use super::super::share_viewer::{ViewerMove, ViewerPlace};
use super::PlaybackModel;
use crate::app::overlay::Overlay;
use crate::desktop::WindowSeen;
use crate::player::PlayerWindow;

impl From<ViewerPlace> for PlayerWindow {
    fn from(place: ViewerPlace) -> Self {
        match place {
            ViewerPlace::Call => Self::Main,
            ViewerPlace::Window => Self::Separate,
            ViewerPlace::Fullscreen(_) => Self::Fullscreen,
        }
    }
}

/// The same window, as the system is followed.
fn followed(window: PlayerWindow) -> WindowOf {
    match window {
        PlayerWindow::Main => WindowOf::Main,
        PlayerWindow::Separate => WindowOf::PlayerSeparate,
        PlayerWindow::Fullscreen => WindowOf::PlayerFullscreen,
    }
}

impl PlaybackModel {
    /// Where the videos are watched; the call view as long as they are not.
    pub(crate) fn place(&self) -> ViewerPlace {
        let watch = self.watch.as_ref();
        watch.map_or(ViewerPlace::Call, |watch| watch.shown_in)
    }

    /// Last place of the separate window once it is closed, given once.
    pub(in super::super) fn closed_window(&mut self) -> Option<WindowPlacement> {
        let open = self.place().window_open();
        self.moved.take_if(|_| !open)
    }

    /// Can this action come from the windows of the player? Like those of the
    /// shares, they are not under what is open in the main window (F154): it
    /// goes through, and closes no menu there.
    pub(in super::super) fn acts_apart(&self, intent: &Intent) -> bool {
        self.place() != ViewerPlace::Call
            && matches!(
                intent,
                Intent::Playback(
                    PlaybackIntent::Move(_)
                        | PlaybackIntent::Stop
                        | PlaybackIntent::Watch
                        | PlaybackIntent::Rejoin
                        | PlaybackIntent::Resynchronize
                ) | Intent::PlaybackOrder(..)
                    | Intent::Slide(Slider::PlaybackVolume | Slider::Shared(_), _)
                    | Intent::StepSlider(Slider::PlaybackVolume | Slider::Shared(_), _)
            )
    }
}

impl AppModel {
    /// To a window of its own, to fullscreen, or back. Back in the call, the
    /// call is displayed, as for a share; but not under a window that refuses
    /// this change of screen.
    pub(super) fn move_player(
        &mut self,
        action: ViewerMove,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let seen = self.watches_a_video(states);
        let Some(watch) = self.playback.watch.as_mut().filter(|_| seen) else {
            return Vec::new();
        };
        let before = watch.shown_in;
        let after = before.after(action, watch.failed.is_none());
        watch.shown_in = after;
        if before.fullscreen() && !after.fullscreen() {
            let now = self.storage.clock.now();
            let windows = &mut self.share.follow.windows;
            windows.uncover(followed(after.into()), WindowOf::PlayerFullscreen, now);
        }
        let back = before != ViewerPlace::Call && after == ViewerPlace::Call;
        let mut commands = if back && self.accepts(&Intent::OpenCall) {
            self.open_call(states)
        } else {
            Vec::new()
        };
        commands.extend(self.follow_playback(states));
        commands
    }

    /// The main window is put away: the video opened apart does not outlive
    /// it. It waits in the call, paused, for the window to be back.
    pub(super) fn main_window_closed(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        if self.playback.place() == ViewerPlace::Call {
            return Vec::new();
        }
        let now = self.storage.clock.now();
        self.share.follow.windows.put_away(WindowOf::Main, now);
        if let Some(watch) = &mut self.playback.watch {
            watch.shown_in = ViewerPlace::Call;
        }
        self.follow_playback(states)
    }

    /// The separate window moved or changed size: kept once it closes.
    pub(in super::super) fn place_player_window(
        &mut self,
        placement: WindowPlacement,
    ) -> Vec<Command> {
        if self.playback.place().window_open() {
            self.playback.moved = Some(placement);
        }
        Vec::new()
    }

    /// Where to open the separate window.
    pub(crate) fn player_window_kept(&self) -> Option<&WindowPlacement> {
        let moved = self.playback.moved.as_ref();
        moved.or(self.prefs.viewer_windows.player.as_ref())
    }

    /// Is a window of the player on screen, outside the main one?
    pub(super) fn player_seen_apart(&self, states: &dyn ServerStates) -> bool {
        match self.player_carrier() {
            PlayerCarrier::Call { .. } => false,
            // Closed while music plays.
            PlayerCarrier::Apart(look) => {
                look.seen == WindowSeen::Visible && self.watches_a_video(states)
            }
        }
    }

    /// What is seen of the window that carries the player, for the rule
    /// (F533).
    pub(super) fn player_carrier(&self) -> PlayerCarrier {
        match PlayerWindow::from(self.playback.place()) {
            PlayerWindow::Main => PlayerCarrier::Call {
                over: Overlay::first_over_the_call(self),
            },
            window @ (PlayerWindow::Separate | PlayerWindow::Fullscreen) => {
                PlayerCarrier::Apart(self.share.follow.windows.look(followed(window)))
            }
        }
    }
}

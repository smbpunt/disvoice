//! From the watched videos to what is received of them: after each action or
//! event, the scene is given to the rule ([`video_plan`]), whose answer goes
//! to the server (`set_video_views`, one list in flight, [`ViewList`]) and to
//! the chain. No other place asks for a view.
//!
//! [`ViewList`]: crate::media::views::ViewList

use std::time::{Duration, Instant};

use disvoice_protocol::{VideoViews, ViewVersion};

use super::super::command::{Command, ShareCommand, ShareRequest};
use super::super::intent::{Intent, PlaybackIntent, VideoIntent};
use super::super::panels::Panel;
use super::super::states::ServerStates;
use super::super::video_plan::{self, Candidate, DrawnSize, Frame, MainView, Scene};
use super::super::window_follow::{FollowedWindows, WindowOf};
use super::AppModel;
use super::share::{OwnShare, request};
use super::share_viewer::{ViewerMove, ViewerPlace};
use crate::desktop::{WindowLook, WindowSeen};
use crate::media::VideoId;

/// A resize changes the versions once, at the end of this time (F468); a
/// click changes them at once.
const RESIZE_GROUPED: Duration = Duration::from_millis(250);

/// What the chain was last told, and what the rule needs besides the list of
/// the watched videos.
#[derive(Debug, Clone, Default)]
pub(crate) struct VideoFollow {
    /// Views the `screen` session receives.
    received: VideoViews,
    /// Watched videos that are drawn nowhere, for the chain.
    hidden: Vec<VideoId>,
    /// First size reported since the versions last followed.
    resized: Option<Instant>,
    /// What can be seen of the windows.
    pub(super) windows: FollowedWindows,
}

impl VideoFollow {
    /// The session is gone: the next one is to be told everything.
    pub(super) fn session_gone(&mut self) {
        self.received = VideoViews::default();
        self.hidden.clear();
    }

    fn sizes_settle_in(&self, now: Instant) -> Option<Duration> {
        let elapsed = now.saturating_duration_since(self.resized?);
        Some(RESIZE_GROUPED.saturating_sub(elapsed))
    }
}

impl AppModel {
    /// Follows the watched videos: the session receives what the rule wants at
    /// once, without waiting for the server, then the list leaves if it is due.
    pub(super) fn follow_videos(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        self.follow_webcams(states);
        self.forget_ended_bubbles(states);
        let mut commands = self.follow_playback(states);
        let Some(place) = self.share.place else {
            return commands;
        };
        self.drop_ended_videos(place, states);
        let plan = video_plan::plan(&self.scene(states));
        let wanted: Vec<_> = plan.iter().map(|planned| planned.wanted).collect();
        self.share.views.show(&wanted);
        let (server, _) = place;
        let views = self.share.views.wanted();
        if *views != self.share.follow.received {
            self.share.follow.received = views.clone();
            let views = views.clone();
            commands.push(Command::Share(if views.as_slice().is_empty() {
                ShareCommand::Unwatch
            } else {
                ShareCommand::Receive { server, views }
            }));
        }
        let hidden = plan.iter().filter(|planned| !planned.drawn);
        let hidden: Vec<_> = hidden.map(|planned| planned.wanted.video).collect();
        if hidden != self.share.follow.hidden {
            self.share.follow.hidden.clone_from(&hidden);
            commands.push(Command::Share(ShareCommand::Hide(hidden)));
        }
        if let Some((number, message)) = self.share.views.next() {
            commands.push(request(server, message, ShareRequest::Views(number)));
        }
        commands
    }

    /// Is the screen to stay on (F489)?
    pub(crate) fn wants_screen_awake(&self, states: &dyn ServerStates) -> bool {
        self.video_plays() || video_plan::share_in_sight(&video_plan::plan(&self.scene(states)))
    }

    /// Is my own share drawn in the call view (F459)? Its images are prepared
    /// for the screen only then.
    pub(crate) fn own_share_in_sight(&self, states: &dyn ServerStates) -> bool {
        let shown = self.share.outgoing.live().is_some() && self.share.own == OwnShare::Shown;
        shown && self.call_in_sight(states)
    }

    /// Same for my own webcam (F480).
    pub(crate) fn own_webcam_in_sight(&self, states: &dyn ServerStates) -> bool {
        self.own_webcam(states).is_some() && self.call_in_sight(states)
    }

    /// My webcam, when it is on and not hidden from me.
    pub(crate) fn own_webcam(&self, states: &dyn ServerStates) -> Option<VideoId> {
        let (server, _) = self.share.place.filter(|_| self.webcam.is_live())?;
        let me = states.state(server)?.user_id();
        (!self.share.webcams.hidden(me, me)).then(|| VideoId::webcam(me))
    }

    /// Can the call view be seen, without the launcher over it?
    fn call_in_sight(&self, states: &dyn ServerStates) -> bool {
        let scene = self.scene(states);
        scene.main_view == MainView::Call
            && scene.main_window == WindowSeen::Visible
            && self.launcher.is_none()
    }

    pub(super) fn scene(&self, states: &dyn ServerStates) -> Scene {
        // The settings are a page of their own; the other panels are laid over
        // the call view (F467).
        let settings = matches!(self.panel, Some(Panel::Settings(_)));
        let windows = &self.share.follow.windows;
        let videos = self.share.watched.iter().map(|watched| {
            let carrier = self.share.watched.carrier(watched.video);
            let shown = carrier.unwrap_or(watched);
            Candidate {
                video: watched.video,
                place: shown.place,
                frame: carrier.map_or(Frame::Own, |_| Frame::Bubble),
                window: windows.seen(match shown.place {
                    ViewerPlace::Call => WindowOf::Main,
                    ViewerPlace::Window => WindowOf::Separate(shown.video),
                    ViewerPlace::Fullscreen(_) => WindowOf::Fullscreen(shown.video),
                }),
                size: watched.settled,
                sound: watched.sound,
            }
        });
        Scene {
            main_window: windows.seen(WindowOf::Main),
            main_view: if self.call_shown(states) && !settings {
                MainView::Call
            } else {
                MainView::Elsewhere
            },
            large: self.share.watched.large(),
            videos: videos.collect(),
        }
    }

    /// The interface draws this video at another size (F468).
    pub(super) fn video_drawn(&mut self, video: VideoId, size: DrawnSize) {
        let Some(watched) = self.share.watched.get_mut(video) else {
            return;
        };
        if watched.drawn == Some(size) {
            return;
        }
        watched.drawn = Some(size);
        let now = self.storage.clock.now();
        self.share.follow.resized.get_or_insert(now);
    }

    /// The system shows a window otherwise, or it is closed.
    pub(super) fn window_looked(&mut self, window: WindowOf, look: Option<WindowLook>) {
        let now = self.storage.clock.now();
        self.share.follow.windows.report(window, look, now);
    }

    /// Time left before the versions follow the sizes reported, or the state
    /// of a window.
    pub(crate) fn videos_settle_in(&self) -> Option<Duration> {
        let now = self.storage.clock.now();
        let sizes = self.share.follow.sizes_settle_in(now);
        let windows = self.share.follow.windows.settle_in(now);
        sizes.into_iter().chain(windows).min()
    }

    /// That time may be over: the versions follow. A fullscreen that the
    /// system left goes back to where it came from, as with Escape.
    pub(crate) fn settle_videos(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        if self.videos_settle_in() != Some(Duration::ZERO) {
            return Vec::new();
        }
        let now = self.storage.clock.now();
        if self.share.follow.sizes_settle_in(now) == Some(Duration::ZERO) {
            self.share.follow.resized = None;
            self.share.watched.settle_sizes();
        }
        let mut commands = Vec::new();
        for window in self.share.follow.windows.settle(now) {
            let left = match window {
                WindowOf::Fullscreen(video) => Intent::Video(VideoIntent::ExitFullscreen(video)),
                WindowOf::PlayerFullscreen => {
                    Intent::Playback(PlaybackIntent::Move(ViewerMove::ExitFullscreen))
                }
                // None of them fills a screen.
                WindowOf::Main | WindowOf::Separate(_) | WindowOf::PlayerSeparate => continue,
            };
            commands.extend(self.handle_intent(left, states));
        }
        commands.extend(self.follow_videos(states));
        commands
    }

    /// Does the server send less than what is asked of this video, my
    /// connection being too slow (F487)? What is asked does not change.
    pub(crate) fn served_less(&self, video: VideoId, states: &dyn ServerStates) -> bool {
        let state = self
            .share
            .place
            .and_then(|(server, _)| states.state(server));
        let mut views = self.share.views.wanted().as_slice().iter();
        let view = views.find(|view| VideoId::of(view) == video);
        let Some((state, view)) = state.zip(view) else {
            return false;
        };
        matches!(
            (view.version, state.lowered_view(view.slot, view.mark)),
            (
                ViewVersion::Full,
                Some(ViewVersion::Light | ViewVersion::Paused)
            ) | (ViewVersion::Light, Some(ViewVersion::Paused))
        )
    }
}

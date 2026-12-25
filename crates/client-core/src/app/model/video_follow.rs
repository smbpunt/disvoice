//! From the watched videos to what is received of them: after each action or
//! event, the scene is given to the rule ([`video_plan`]), whose answer goes
//! to the server (`set_video_views`, one list in flight, [`ViewList`]) and to
//! the chain. No other place asks for a view.
//!
//! [`ViewList`]: crate::media::views::ViewList

use std::time::{Duration, Instant};

use disvoice_protocol::{VideoViews, ViewVersion};

use super::super::command::{Command, ShareCommand, ShareRequest};
use super::super::panels::Panel;
use super::super::states::ServerStates;
use super::super::video_plan::{self, Candidate, DrawnSize, MainView, Scene, WindowSeen};
use super::AppModel;
use super::share::{OwnShare, request};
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
    /// What can be seen of the main window.
    pub(crate) main_window: WindowSeen,
}

impl VideoFollow {
    /// The session is gone: the next one is to be told everything.
    pub(super) fn session_gone(&mut self) {
        self.received = VideoViews::default();
        self.hidden.clear();
    }
}

impl AppModel {
    /// Follows the watched videos: the session receives what the rule wants at
    /// once, without waiting for the server, then the list leaves if it is due.
    pub(super) fn follow_videos(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(place) = self.share.place else {
            return Vec::new();
        };
        self.drop_ended_videos(place, states);
        let plan = video_plan::plan(&self.scene(states));
        let wanted: Vec<_> = plan.iter().map(|planned| planned.wanted).collect();
        self.share.views.show(&wanted);
        let (server, _) = place;
        let mut commands = Vec::new();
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

    /// Is my own share drawn in the call view (F459)? Its images are prepared
    /// for the screen only then.
    pub(crate) fn own_share_in_sight(&self, states: &dyn ServerStates) -> bool {
        let scene = self.scene(states);
        let shown = self.share.outgoing.live().is_some() && self.share.own == OwnShare::Shown;
        shown
            && scene.main_view == MainView::Call
            && scene.main_window == WindowSeen::Visible
            && self.launcher.is_none()
    }

    fn scene(&self, states: &dyn ServerStates) -> Scene {
        // The settings are a page of their own; the other panels are laid over
        // the call view (F467).
        let settings = matches!(self.panel, Some(Panel::Settings(_)));
        let videos = self.share.watched.iter().map(|watched| Candidate {
            video: watched.video,
            place: watched.place,
            window: WindowSeen::default(),
            size: watched.settled,
            sound: watched.sound,
        });
        Scene {
            main_window: self.share.follow.main_window,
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

    /// Time left before the versions follow the sizes reported.
    pub(crate) fn videos_settle_in(&self) -> Option<Duration> {
        let since = self.share.follow.resized?;
        let elapsed = self.storage.clock.now().saturating_duration_since(since);
        Some(RESIZE_GROUPED.saturating_sub(elapsed))
    }

    /// That time may be over: the versions follow.
    pub(crate) fn settle_videos(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        if self.videos_settle_in() != Some(Duration::ZERO) {
            return Vec::new();
        }
        self.share.follow.resized = None;
        self.share.watched.settle_sizes();
        self.follow_videos(states)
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

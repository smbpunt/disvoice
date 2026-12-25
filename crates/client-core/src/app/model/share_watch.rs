//! Watched videos (F461 to F463): what the user does with them, and the
//! answers of the server and of the chain. What is then asked of the server
//! follows from the list, in `video_follow`.

use disvoice_protocol::{ChannelId, ErrorCode, UserId, VideoEvent, VideoKind, VideoView};

use super::super::command::Command;
use super::super::intent::VideoIntent;
use super::super::states::ServerStates;
use super::super::time::TimeZoneChoice;
use super::AppModel;
use super::share::{OwnShare, Place};
use super::share_viewer::{ViewerMove, ViewerPlace};
use super::watched::{WatchState, Watched};
use super::webcams_seen::{Failure, Sight, view_refusal};
use crate::i18n::{ConnectionText, Lang, ShareLabel, ShareText, Translated};
use crate::media::VideoId;
use crate::media::views::ListNumber;
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;

/// Channel where this video is in progress, if it is.
fn channel_of(state: &ServerState, video: VideoId) -> Option<ChannelId> {
    match video.kind {
        VideoKind::Share => {
            let mut shares = state.shares().iter();
            let share = shares.find(|share| share.user_id == video.user)?;
            Some(share.channel_id)
        }
        VideoKind::Webcam => {
            let mut webcams = state.webcams().iter();
            let webcam = webcams.find(|webcam| webcam.user_id == video.user)?;
            Some(webcam.channel_id)
        }
    }
}

/// Refusal to watch a share, in plain words (F120).
fn watch_refusal(error: &RequestError, zone: TimeZoneChoice, lang: Lang) -> String {
    let label = match error {
        RequestError::Rejected(ErrorCode::NotFound) => ShareLabel::Ended,
        RequestError::Rejected(ErrorCode::InvalidState) => ShareLabel::JoinSharerVoice,
        other => return ConnectionText::Request(other.clone(), zone).text(lang),
    };
    label.text(lang).to_owned()
}

impl AppModel {
    pub(super) fn video_intent(
        &mut self,
        action: VideoIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let watched = &mut self.share.watched;
        match action {
            VideoIntent::Watch(video) => return self.watch(video, states),
            VideoIntent::WatchAll => return self.watch_all(states),
            VideoIntent::StopWatching(video) => {
                watched.retain(|other| other.video != video);
                if video.kind == VideoKind::Webcam {
                    self.hide_webcam(video.user, states);
                }
            }
            VideoIntent::HideWebcams => self.show_webcams(Sight::Hidden, states),
            VideoIntent::ShowWebcams => self.show_webcams(Sight::Shown, states),
            VideoIntent::ToggleSound(video) => watched.toggle_sound(video),
            VideoIntent::ToggleLarge(video) => watched.toggle_large(video),
            VideoIntent::MoveBubble(user, place) => self.move_bubble(user, place),
            VideoIntent::Drawn(video, size) => self.video_drawn(video, size),
            VideoIntent::Window(window, look) => self.window_looked(window, look),
            VideoIntent::OpenWindow(video) => {
                return self.move_viewer(video, ViewerMove::OpenWindow, states);
            }
            VideoIntent::BringBack(video) => {
                return self.move_viewer(video, ViewerMove::BringBack, states);
            }
            VideoIntent::ToggleFullscreen(video) => {
                return self.move_viewer(video, ViewerMove::ToggleFullscreen, states);
            }
            VideoIntent::ToggleOwnShare => {
                self.share.own = match self.share.own {
                    OwnShare::Shown => OwnShare::Hidden,
                    OwnShare::Hidden => OwnShare::Shown,
                };
            }
            VideoIntent::ExitFullscreen(video) => {
                return self.move_viewer(video, ViewerMove::ExitFullscreen, states);
            }
        }
        Vec::new()
    }

    /// Where one can watch, said otherwise.
    fn watch_place(&mut self, states: &dyn ServerStates) -> Option<Place> {
        let place = self.voice_place(states);
        if place.is_none() {
            self.notice = Some(ShareLabel::JoinVoiceToWatch.translated());
        }
        place.filter(|_| self.share.can_watch)
    }

    /// "Watch" (F120, F185, F461): a video of the voice channel one is in is
    /// added to those already watched, in place of the avatars, and the call
    /// view of its room comes on screen (from the room's chat, for example).
    /// A webcam hidden, mine included, is shown again; one that failed is tried
    /// again (F478).
    fn watch(&mut self, video: VideoId, states: &dyn ServerStates) -> Vec<Command> {
        // Even without a decoder: mine needs none, and that of another says so
        // in its place.
        if video.kind == VideoKind::Webcam {
            self.show_webcam(video.user, states);
        }
        let Some((server, channel)) = self.watch_place(states) else {
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        if video.user == state.user_id() {
            return Vec::new();
        }
        match channel_of(state, video) {
            Some(at) if at == channel => {}
            Some(_) => return Vec::new(),
            None => {
                // Clicked at the moment it stopped.
                self.say_ended(video);
                return Vec::new();
            }
        }
        self.add_watched((server, channel), [video]);
        let place = self.share.watched.get(video).map(|watched| watched.place);
        if place == Some(ViewerPlace::Call) {
            self.open_call(states)
        } else {
            Vec::new()
        }
    }

    /// "Watch all" (F461): the shares in progress now, the oldest first.
    fn watch_all(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = self.watch_place(states) else {
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let others = state
            .shares()
            .iter()
            .filter(|share| share.channel_id == channel && share.user_id != state.user_id());
        let videos: Vec<_> = others.map(|share| VideoId::share(share.user_id)).collect();
        if videos.is_empty() {
            return Vec::new();
        }
        self.add_watched((server, channel), videos);
        self.open_call(states)
    }

    fn add_watched(&mut self, place: Place, videos: impl IntoIterator<Item = VideoId>) {
        self.share.place = Some(place);
        self.share.retries = 0;
        let volume = self.prefs.audio.share_volume;
        for video in videos {
            self.share.watched.add(video, volume);
        }
    }

    /// A share asked for is not there any more: said, otherwise the click
    /// would seem to do nothing.
    fn say_ended(&mut self, video: VideoId) {
        if video.kind == VideoKind::Share {
            self.notice = Some(Translated::new(|lang| {
                ShareText::WatchFailed(ShareLabel::Ended.text(lang).to_owned()).text(lang)
            }));
        }
    }

    /// The videos that are no longer in the channel go away, their window and
    /// fullscreen with them (F154). The server does not refuse a view of a
    /// video that has just stopped: one still awaited is said here.
    pub(super) fn drop_ended_videos(
        &mut self,
        (server, channel): Place,
        states: &dyn ServerStates,
    ) {
        let Some(state) = states.state(server) else {
            return;
        };
        let there = |video| channel_of(state, video) == Some(channel);
        let missed = self.share.watched.iter().find_map(|watched| {
            let share = watched.video.kind == VideoKind::Share;
            let missed = share && watched.state == WatchState::Requested && !there(watched.video);
            missed.then_some(watched.video)
        });
        self.share.watched.retain(|watched| there(watched.video));
        if let Some(video) = missed {
            self.say_ended(video);
        }
    }

    /// List accepted: the videos it holds are no longer awaited.
    pub(super) fn views_accepted(&mut self, number: ListNumber) {
        if self.share.views.accepted(number) {
            // Under the number wanted now: one taken away then watched again
            // meanwhile is still awaited.
            let wanted = self.share.views.wanted().as_slice();
            let same = |view: &&VideoView| {
                let mut wanted = wanted.iter();
                wanted.any(|other| (other.slot, other.mark) == (view.slot, view.mark))
            };
            let views = self.share.views.served().as_slice();
            for view in views.iter().filter(same) {
                if let Some(watched) = self.share.watched.get_mut(VideoId::of(view)) {
                    watched.state = WatchState::Viewing;
                }
            }
        }
    }

    /// List refused: a newer one leaves instead, if there is one; otherwise
    /// the videos still awaited are given up, and those the server already
    /// sends go on.
    pub(super) fn views_refused(&mut self, number: ListNumber, error: &RequestError) {
        if !self.share.views.refused(number) || self.share.views.is_due() {
            return;
        }
        let awaited = |watched: &Watched| watched.state != WatchState::Viewing;
        let refused = self.share.watched.iter().filter(|held| awaited(held));
        let refused: Vec<_> = refused.map(|held| held.video).collect();
        let share = refused.iter().any(|video| video.kind == VideoKind::Share);
        self.share.watched.retain(|watched| !awaited(watched));
        let zone = self.zone;
        // Nobody clicked for the rest: nothing new was asked for, or webcams.
        // Next to a share, they may have nothing to do with the refusal: they
        // are asked for again without it.
        if !share {
            tracing::warn!("list of views refused: {error}");
            self.webcams_failed(&refused, &Failure::Webcam(view_refusal(error, zone)));
            return;
        }
        self.notice = Some(Translated::new(|lang| {
            ShareText::WatchFailed(watch_refusal(error, zone, lang)).text(lang)
        }));
    }

    /// A video of `user` started or stopped: the list leaves again if it is
    /// one of the others in the channel where one watches.
    pub(super) fn video_changed(
        &mut self,
        server: ServerId,
        channel: ChannelId,
        user: UserId,
        states: &dyn ServerStates,
    ) {
        let mine = states
            .state(server)
            .is_some_and(|state| state.user_id() == user);
        if !mine && self.share.place == Some((server, channel)) {
            self.share.views.send_again();
        }
    }

    /// Message of protocol 12. The share chain reads the limits and the
    /// versions to send itself; the views served less than asked are read in
    /// the server state (F487).
    pub(super) fn video_event(
        &mut self,
        server: ServerId,
        event: &VideoEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match event {
            VideoEvent::WebcamStarted {
                user_id,
                channel_id,
            } => {
                self.webcam_started(server, *user_id, states);
                self.video_changed(server, *channel_id, *user_id, states);
                Vec::new()
            }
            VideoEvent::WebcamStopped {
                user_id,
                channel_id,
                reason,
            } => {
                self.video_changed(server, *channel_id, *user_id, states);
                self.webcam_stopped(server, *user_id, *reason, states)
            }
            VideoEvent::ShareUpdated { .. }
            | VideoEvent::VideoVersionsWanted { .. }
            | VideoEvent::VideoViewsServed { .. }
            | VideoEvent::ShareWatchers { .. }
            | VideoEvent::VideoLimitsChanged { .. } => Vec::new(),
        }
    }

    /// This video cannot be decoded: it goes away, the others stay.
    pub(super) fn view_failed(&mut self, video: VideoId, error: &Translated) {
        if self.share.watched.get(video).is_none() {
            return;
        }
        self.share.watched.retain(|watched| watched.video != video);
        match video.kind {
            VideoKind::Share => {
                self.notice = Some(Translated::new(|lang| {
                    ShareText::ViewFailed(error.text(lang).to_owned()).text(lang)
                }));
            }
            VideoKind::Webcam => {
                tracing::warn!("webcam not displayed: {}", error.text(Lang::En));
                self.webcams_failed(&[video], &Failure::Webcam(error.clone()));
            }
        }
    }
}

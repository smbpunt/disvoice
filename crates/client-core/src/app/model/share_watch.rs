//! Watched share (F120): one at a time, asked for by the whole list of views
//! (`set_video_views`, [`ViewList`]), sent again when the `screen` session
//! opens again and each time a video of the channel starts or stops.
//!
//! [`ViewList`]: crate::media::views::ViewList

use disvoice_protocol::{ChannelId, ErrorCode, UserId, VideoEvent};

use super::super::command::{Command, ShareCommand, ShareRequest};
use super::super::states::ServerStates;
use super::super::time::TimeZoneChoice;
use super::AppModel;
use super::share::{MAX_RETRIES, Watching, request};
use super::share_viewer::ViewerPlace;
use crate::i18n::{ConnectionText, Lang, ShareLabel, ShareText, Translated};
use crate::media::views::ListNumber;
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;

/// Share of `sharer` in progress in `channel`?
fn shares_in(state: &ServerState, channel: ChannelId, sharer: UserId) -> bool {
    state
        .shares()
        .iter()
        .any(|share| share.user_id == sharer && share.channel_id == channel)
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
    /// "Watch" (F120): a share of the voice channel one is in; it
    /// replaces the one that was being watched.
    pub(super) fn watch(&mut self, sharer: UserId, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = self.voice_place(states) else {
            self.notice = Some(ShareLabel::JoinVoiceToWatch.translated());
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let mine = sharer == state.user_id();
        if !self.share.can_watch || mine || !shares_in(state, channel, sharer) {
            return Vec::new();
        }
        if self.share.watching.sharer() == Some(sharer) {
            return Vec::new();
        }
        self.share.place = Some((server, channel));
        self.share.retries = 0;
        self.share.views.watch(Some(sharer));
        self.request_view(server, sharer)
    }

    /// Nothing is shown any more until the server accepts the list.
    fn request_view(&mut self, server: ServerId, sharer: UserId) -> Vec<Command> {
        self.share.watching = Watching::Requested { sharer };
        let mut commands = vec![Command::Share(ShareCommand::AwaitView(server))];
        commands.extend(self.send_views(server));
        commands
    }

    /// Sends the list of views, if it is due and none is in flight.
    fn send_views(&mut self, server: ServerId) -> Option<Command> {
        let (number, message) = self.share.views.next()?;
        Some(request(server, message, ShareRequest::Views(number)))
    }

    pub(super) fn stop_watching(&mut self) -> Vec<Command> {
        let Some((server, _)) = self.share.place else {
            return Vec::new();
        };
        if self.share.watching == Watching::None {
            return Vec::new();
        }
        self.unwatched();
        let mut commands = vec![Command::Share(ShareCommand::Unwatch)];
        commands.extend(self.send_views(server));
        commands
    }

    /// Nothing watched any more: the share window and fullscreen
    /// close (F154).
    pub(super) fn unwatched(&mut self) {
        self.share.watching = Watching::None;
        self.share.viewer = ViewerPlace::Call;
        self.share.views.watch(None);
    }

    /// List accepted: a newer one leaves; the share asked for is shown, once
    /// it is the one the server sends.
    pub(super) fn views_accepted(&mut self, server: ServerId, number: ListNumber) -> Vec<Command> {
        if !self.share.views.accepted(number) {
            return Vec::new();
        }
        let mut commands = Vec::new();
        if let Watching::Requested { sharer } = self.share.watching
            && self.share.views.is_served()
        {
            self.share.watching = Watching::Viewing { sharer };
            commands.push(Command::Share(ShareCommand::View { server, sharer }));
        }
        commands.extend(self.send_views(server));
        commands
    }

    /// List refused: a newer one leaves instead; otherwise the share the
    /// server still sends resumes, if it is still there.
    pub(super) fn views_refused(
        &mut self,
        server: ServerId,
        number: ListNumber,
        error: &RequestError,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if !self.share.views.refused(number) {
            return Vec::new();
        }
        if let Some(newer) = self.send_views(server) {
            return vec![newer];
        }
        let Watching::Requested { sharer } = self.share.watching else {
            // Nothing new was asked for: what is watched does not change.
            tracing::debug!("list of views refused: {error}");
            return Vec::new();
        };
        let zone = self.zone;
        self.notice = Some(Translated::new(|lang| {
            ShareText::WatchFailed(watch_refusal(error, zone, lang)).text(lang)
        }));
        let place = self.share.place.map(|(_, channel)| channel);
        let place = place.zip(states.state(server));
        let resumed = self.share.views.served().filter(|served| {
            *served != sharer
                && place.is_some_and(|(channel, state)| shares_in(state, channel, *served))
        });
        let Some(sharer) = resumed else {
            return self.stop_watching();
        };
        self.share.views.resume();
        self.share.watching = Watching::Viewing { sharer };
        vec![Command::Share(ShareCommand::View { server, sharer })]
    }

    /// A video of `user` started or stopped: the list leaves again if it is
    /// one of the others in the channel where one watches.
    pub(super) fn video_changed(
        &mut self,
        server: ServerId,
        channel: ChannelId,
        user: UserId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let mine = states
            .state(server)
            .is_some_and(|state| state.user_id() == user);
        if mine || self.share.place != Some((server, channel)) {
            return Vec::new();
        }
        self.share.views.send_again();
        self.send_views(server).into_iter().collect()
    }

    /// Message of protocol 12. The share chain reads the limits and the
    /// versions to send itself.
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
            }
            | VideoEvent::WebcamStopped {
                user_id,
                channel_id,
                ..
            } => self.video_changed(server, *channel_id, *user_id, states),
            VideoEvent::ShareUpdated { .. }
            | VideoEvent::VideoVersionsWanted { .. }
            | VideoEvent::VideoViewsServed { .. }
            | VideoEvent::ShareWatchers { .. }
            | VideoEvent::VideoLimitsChanged { .. } => Vec::new(),
        }
    }

    pub(super) fn view_failed(&mut self, error: &Translated) -> Vec<Command> {
        if !matches!(self.share.watching, Watching::Viewing { .. }) {
            return Vec::new();
        }
        self.notice = Some(Translated::new(|lang| {
            ShareText::ViewFailed(error.text(lang).to_owned()).text(lang)
        }));
        self.stop_watching()
    }

    /// `screen` session lost: the watched share is requested again, at most
    /// [`MAX_RETRIES`] times in a row.
    pub(super) fn watching_link_lost(&mut self) -> Vec<Command> {
        let (Some(sharer), Some((server, _))) = (self.share.watching.sharer(), self.share.place)
        else {
            return Vec::new();
        };
        if self.share.retries < MAX_RETRIES {
            self.share.retries += 1;
            self.share.views.send_again();
            return self.request_view(server, sharer);
        }
        self.notice = Some(ShareLabel::WatchingLinkLost.translated());
        self.stop_watching()
    }
}

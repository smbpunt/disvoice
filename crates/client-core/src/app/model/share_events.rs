//! Screen share: server responses (`ack`, refusal, `share_stopped`),
//! those of the engine's share chain, and alignment with the voice
//! (leaving voice closes the `screen` session).

use disvoice_protocol::{ChannelId, ErrorCode, ShareEnd, ShareStopReason, UserId, VideoKind};

use super::super::command::{Command, ShareCommand, ShareRequest};
use super::super::states::ServerStates;
use super::super::time::TimeZoneChoice;
use super::AppModel;
use super::share::{MAX_RETRIES, Outgoing, ShareEvent, request};
use super::webcams_seen::Failure;
use crate::i18n::{ConnectionText, Lang, Notice, ShareLabel, ShareText, WebcamLabel};
use crate::media::{SendState, SourceEnd};
use crate::servers::{RequestError, ServerId};

/// Refusal of `start_share`, in plain words (F118, F119).
pub(super) fn start_refusal(error: &RequestError, zone: TimeZoneChoice, lang: Lang) -> String {
    let label = match error {
        RequestError::Rejected(ErrorCode::ShareLimitReached) => ShareLabel::LimitReached,
        RequestError::Rejected(ErrorCode::Forbidden) => ShareLabel::Forbidden,
        RequestError::Rejected(ErrorCode::InvalidState) => ShareLabel::JoinFirst,
        other => return ConnectionText::Request(other.clone(), zone).text(lang),
    };
    label.text(lang).to_owned()
}

/// Is the video to stop, share or webcam, over all the same? Nothing is then to
/// be said (F124, F561).
fn already_over(stop: &ShareRequest, error: &RequestError) -> bool {
    match error {
        // Stopped by an admin, or with the voice of its owner (another channel
        // joined, voice left), before this request came.
        RequestError::Rejected(ErrorCode::NotFound) => true,
        // My own ends with my session, which the server closes with its voice:
        // the connection is said to be lost, that is the one thing to know.
        RequestError::NotConnected | RequestError::Interrupted => {
            matches!(stop, ShareRequest::Stop | ShareRequest::StopWebcam)
        }
        _ => false,
    }
}

impl AppModel {
    /// `ack` of a share request.
    pub(super) fn share_acked(&mut self, server: ServerId, why: ShareRequest) -> Vec<Command> {
        if self.share.place.map(|(at, _)| at) != Some(server) {
            return Vec::new();
        }
        match (why, &self.share.outgoing) {
            (ShareRequest::Start, Outgoing::Announcing(shared)) => {
                self.share.outgoing = Outgoing::Live {
                    shared: shared.clone(),
                    change: None,
                    too_large: false,
                };
                vec![Command::Share(ShareCommand::Begin(server))]
            }
            (ShareRequest::Update, outgoing) => {
                let made = outgoing
                    .is_changing()
                    .then_some(Command::Share(ShareCommand::Replace));
                made.into_iter().collect()
            }
            (ShareRequest::StartWebcam(turn), _) => self.webcam_acked(server, turn),
            (ShareRequest::Views(number), _) => {
                self.views_accepted(number);
                Vec::new()
            }
            (
                ShareRequest::Start
                | ShareRequest::UpdateBack
                | ShareRequest::Stop
                | ShareRequest::StopOther
                | ShareRequest::StopWebcam
                | ShareRequest::StopOtherWebcam,
                _,
            ) => Vec::new(),
        }
    }

    /// Refusal or failure of a share request.
    pub(super) fn share_failed(&mut self, why: ShareRequest, error: &RequestError) -> Vec<Command> {
        let zone = self.zone;
        match why {
            ShareRequest::Start => {
                if !matches!(self.share.outgoing, Outgoing::Announcing(_)) {
                    return Vec::new();
                }
                self.share.outgoing = Outgoing::Idle;
                self.say(|lang| ShareText::Refused(start_refusal(error, zone, lang)));
                vec![Command::Share(ShareCommand::StopSending)]
            }
            ShareRequest::Update => self.change_not_announced(error),
            // The share is over, or its session: the server knows better.
            ShareRequest::UpdateBack => Vec::new(),
            ShareRequest::StartWebcam(turn) => self.webcam_refused(turn, error),
            ShareRequest::Views(number) => {
                self.views_refused(number, error);
                Vec::new()
            }
            ShareRequest::Stop
            | ShareRequest::StopOther
            | ShareRequest::StopWebcam
            | ShareRequest::StopOtherWebcam
                if already_over(&why, error) =>
            {
                Vec::new()
            }
            ShareRequest::StopWebcam | ShareRequest::StopOtherWebcam => {
                self.webcam_stop_failed(error);
                Vec::new()
            }
            ShareRequest::Stop | ShareRequest::StopOther => {
                let reason = |lang| ConnectionText::Request(error.clone(), zone).text(lang);
                self.say(|lang| ShareText::StopFailed(reason(lang)));
                Vec::new()
            }
        }
    }

    /// `share_stopped` (F124): one's own; one being watched goes away with
    /// the share in the server state.
    pub(super) fn share_stopped(
        &mut self,
        server: ServerId,
        (sharer, channel): (UserId, ChannelId),
        reason: ShareStopReason,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if self.share.place.map(|(at, _)| at) != Some(server) {
            return Vec::new();
        }
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let mut commands = Vec::new();
        // The stop by an admin has its banner (mine) or its sound only (that
        // of another), that of a closed window its sound: see `alerts` (F134,
        // F136, F555).
        if self.share.outgoing != Outgoing::Idle && sharer == state.user_id() {
            self.share.outgoing = Outgoing::Idle;
            commands.push(Command::Share(ShareCommand::StopSending));
            match reason {
                ShareStopReason::NotAllowed => self.say(|_| ShareLabel::NoLongerAllowed),
                ShareStopReason::Unknown => self.say(|_| ShareLabel::StoppedByServer),
                ShareStopReason::Stopped
                | ShareStopReason::StoppedByAdmin
                | ShareStopReason::SourceClosed
                | ShareStopReason::LeftVoice => {}
            }
        }
        self.video_changed(server, channel, sharer, states);
        commands
    }

    /// Response of the engine's share chain.
    pub(crate) fn share_event(
        &mut self,
        event: ShareEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let mut commands = match event {
            ShareEvent::Launcher(event) => self.launcher_event(event),
            ShareEvent::BeginFailed(error) => {
                let notice =
                    Notice::new(|lang| ShareText::Interrupted(error.text(lang).to_owned()));
                self.sending_stopped(ShareEnd::Requested, states, notice)
            }
            ShareEvent::Changed => self.source_changed(),
            ShareEvent::ChangeRefused(reason) => self.source_not_changed(&reason),
            // What replaces it is on its way: the engine says it again if the
            // change is not made.
            ShareEvent::SourceEnded(_) if self.share.outgoing.is_changing() => Vec::new(),
            ShareEvent::SourceEnded(why) => {
                let (reason, notice) = match why {
                    SourceEnd::Closed => (ShareEnd::SourceClosed, ShareLabel::WindowClosed),
                    SourceEnd::Interrupted => (ShareEnd::Requested, ShareLabel::CaptureEnded),
                };
                self.sending_stopped(reason, states, Notice::new(|_| notice))
            }
            ShareEvent::ViewFailed(video, error) => {
                self.view_failed(video, &error);
                Vec::new()
            }
            ShareEvent::SendState(state) => {
                if let Outgoing::Live { too_large, .. } = &mut self.share.outgoing {
                    *too_large = state == SendState::TooLargeForCap;
                }
                Vec::new()
            }
            ShareEvent::SessionUp => {
                self.share.retries = 0;
                self.share.webcams.link_is_back();
                Vec::new()
            }
            ShareEvent::SessionLost => self.session_lost(states),
            ShareEvent::WatchSupport(available) => {
                self.share.can_watch = available;
                Vec::new()
            }
            ShareEvent::Webcam(event) => self.webcam_event(event, states),
        };
        commands.extend(self.share_reconcile(states));
        commands
    }

    /// The outgoing share stops on our side: the server is notified.
    fn sending_stopped(
        &mut self,
        reason: ShareEnd,
        states: &dyn ServerStates,
        notice: Notice,
    ) -> Vec<Command> {
        let commands = self.stop_own_share(reason, states);
        if !commands.is_empty() {
            self.tell(notice);
        }
        commands
    }

    /// `screen` session lost, voice still there: the outgoing share and the
    /// webcam resume (F476) and the watched videos are requested again on a new
    /// session, at most [`MAX_RETRIES`] times in a row. Then all stop.
    fn session_lost(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let sharing = matches!(self.share.outgoing, Outgoing::Live { .. });
        let filming = self.webcam.is_live();
        let sending = sharing || filming;
        let watching = !self.share.watched.is_empty();
        self.share.follow.session_gone();
        let Some((server, _)) = self.share.place.filter(|_| sending || watching) else {
            return Vec::new();
        };
        if self.share.retries < MAX_RETRIES {
            self.share.retries += 1;
            let resume = Command::Share(ShareCommand::Resume(server));
            self.share.watched.ask_again();
            self.share.views.send_again();
            return sending.then_some(resume).into_iter().collect();
        }
        // One text for one cause, that of what counts most.
        let lost = if sharing {
            Notice::new(|_| ShareLabel::SendingLinkLost)
        } else if filming {
            Notice::new(|_| WebcamLabel::LinkLost)
        } else {
            Notice::new(|_| ShareLabel::WatchingLinkLost)
        };
        let mut commands = Vec::new();
        let watched: Vec<_> = self.share.watched.iter().map(|held| held.video).collect();
        if watched.iter().any(|video| video.kind == VideoKind::Share) {
            self.tell(lost.clone());
        }
        // Said in their place, where they can be tried again.
        self.webcams_failed(&watched, &Failure::Link);
        self.share.watched.retain(|_| false);
        if filming {
            commands.extend(self.webcam_cut(states, lost.clone()));
        }
        if sharing {
            commands.extend(self.sending_stopped(ShareEnd::Requested, states, lost));
        }
        commands
    }

    /// After each action or event: `screen` session lost, what is received of
    /// the watched videos, what the launcher may still capture, then window
    /// place to keep if one closed.
    pub(super) fn share_reconcile(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let mut commands = self.close_lost_share(states);
        commands.extend(self.follow_videos(states));
        commands.extend(self.settle_launcher(states));
        commands.extend(self.keep_window_place());
        commands
    }

    /// The voice where the `screen` session lives is left, lost or moved:
    /// everything stops, the session closes (the server already closed it).
    fn close_lost_share(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(place) = self.share.place else {
            return Vec::new();
        };
        if self.voice_place(states) == Some(place) {
            return Vec::new();
        }
        // Voice link dropped but place kept server side, joined: it learns of
        // the stop, otherwise the share would stay announced without an image,
        // and the watched one would still be sent for nobody (F468). Voice left
        // or server offline: it already stopped everything.
        let online = self.slot(place.0).is_some_and(super::Slot::is_online);
        let mut commands = Vec::new();
        let withdrawn = self.share.views.withdraw();
        if online && states.active_voice() == Some(place) {
            commands = self.stop_own_share(ShareEnd::Requested, states);
            commands.extend(self.stop_webcam(states));
            commands.extend(
                withdrawn.map(|(number, message)| {
                    request(place.0, message, ShareRequest::Views(number))
                }),
            );
        }
        self.share.place = None;
        self.share.outgoing = Outgoing::Idle;
        self.webcam.forget();
        self.launcher = None;
        self.share.retries = 0;
        self.share.watched.retain(|_| false);
        self.share.webcams.forget_failures();
        self.share.follow.session_gone();
        commands.push(Command::Share(ShareCommand::Close));
        commands
    }
}

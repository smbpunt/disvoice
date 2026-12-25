//! Screen share: server responses (`ack`, refusal, `share_stopped`),
//! those of the engine's share chain, and alignment with the voice
//! (leaving voice closes the `screen` session).

use disvoice_protocol::{ChannelId, ClientMessage, ErrorCode, ShareStopReason, UserId};

use super::super::command::{Command, ShareCommand, ShareRequest};
use super::super::states::ServerStates;
use super::super::time::TimeZoneChoice;
use super::AppModel;
use super::share::{MAX_RETRIES, Outgoing, PickerStage, ShareEvent, request};
use crate::i18n::{ConnectionText, Lang, ShareLabel, ShareText, Translated, WebcamLabel};
use crate::media::{PickError, SendState};
use crate::servers::{RequestError, ServerId};

/// Refusal of `start_share`, in plain words (F118, F119).
fn start_refusal(error: &RequestError, zone: TimeZoneChoice, lang: Lang) -> String {
    let label = match error {
        RequestError::Rejected(ErrorCode::ShareLimitReached) => ShareLabel::LimitReached,
        RequestError::Rejected(ErrorCode::Forbidden) => ShareLabel::Forbidden,
        RequestError::Rejected(ErrorCode::InvalidState) => ShareLabel::JoinFirst,
        other => return ConnectionText::Request(other.clone(), zone).text(lang),
    };
    label.text(lang).to_owned()
}

impl AppModel {
    /// `ack` of a share request.
    pub(super) fn share_acked(&mut self, server: ServerId, why: ShareRequest) -> Vec<Command> {
        if self.share.place.map(|(at, _)| at) != Some(server) {
            return Vec::new();
        }
        match (why, &self.share.outgoing) {
            (ShareRequest::Start, Outgoing::Announcing { source, audio }) => {
                self.share.outgoing = Outgoing::Live {
                    source: *source,
                    audio: *audio,
                    too_large: false,
                };
                vec![Command::Share(ShareCommand::Begin(server))]
            }
            (ShareRequest::StartWebcam(turn), _) => self.webcam_acked(server, turn),
            (ShareRequest::Views(number), _) => {
                self.views_accepted(number);
                Vec::new()
            }
            (
                ShareRequest::Start
                | ShareRequest::Stop
                | ShareRequest::StopOther
                | ShareRequest::StopWebcam,
                _,
            ) => Vec::new(),
        }
    }

    /// Refusal or failure of a share request.
    pub(super) fn share_failed(&mut self, why: ShareRequest, error: &RequestError) -> Vec<Command> {
        let zone = self.zone;
        match why {
            ShareRequest::Start => {
                if !matches!(self.share.outgoing, Outgoing::Announcing { .. }) {
                    return Vec::new();
                }
                self.share.outgoing = Outgoing::Idle;
                self.notice = Some(Translated::new(|lang| {
                    ShareText::Refused(start_refusal(error, zone, lang)).text(lang)
                }));
                vec![Command::Share(ShareCommand::Discard)]
            }
            ShareRequest::StartWebcam(turn) => self.webcam_refused(turn, error),
            ShareRequest::StopWebcam => {
                self.webcam_stop_failed(error);
                Vec::new()
            }
            ShareRequest::Views(number) => {
                self.views_refused(number, error);
                Vec::new()
            }
            ShareRequest::Stop | ShareRequest::StopOther => {
                let reason = |lang| ConnectionText::Request(error.clone(), zone).text(lang);
                let text = Translated::new(|lang| ShareText::StopFailed(reason(lang)).text(lang));
                self.notice = Some(text);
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
        // Announced but not yet accepted: the source is still waiting to be
        // linked, it is dropped; in progress: the capture stops.
        let local = match self.share.outgoing {
            Outgoing::Announcing { .. } => Some(ShareCommand::Discard),
            Outgoing::Live { .. } => Some(ShareCommand::StopSending),
            Outgoing::Idle | Outgoing::Picker(_) => None,
        };
        // The stop by an admin has its banner (mine) or its sound only (that
        // of another): see `alerts` (F134, F136).
        if let Some(local) = local.filter(|_| sharer == state.user_id()) {
            self.share.outgoing = Outgoing::Idle;
            commands.push(Command::Share(local));
            if reason == ShareStopReason::NotAllowed {
                self.notice = Some(ShareLabel::NoLongerAllowed.translated());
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
            ShareEvent::Listed(sources) => self.sources_listed(sources),
            ShareEvent::Opened(result) => self.source_opened(result),
            ShareEvent::BeginFailed(error) => {
                let notice = Translated::new(|lang| {
                    ShareText::Interrupted(error.text(lang).to_owned()).text(lang)
                });
                self.sending_stopped(states, notice)
            }
            ShareEvent::SourceEnded => {
                let notice = ShareLabel::SourceClosed.translated();
                self.sending_stopped(states, notice)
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

    fn sources_listed(&mut self, sources: Option<Vec<crate::media::SourceOption>>) -> Vec<Command> {
        if self.share.outgoing != Outgoing::Picker(PickerStage::Loading) {
            return Vec::new();
        }
        match sources {
            Some(list) => {
                self.share.outgoing = Outgoing::Picker(PickerStage::List(list));
                Vec::new()
            }
            None => {
                self.share.outgoing = Outgoing::Picker(PickerStage::SystemReady);
                Vec::new()
            }
        }
    }

    /// Source opened: the share is announced, with the sound actually
    /// captured (F122). Otherwise, the failure is said, except a cancelled choice.
    fn source_opened(
        &mut self,
        result: Result<
            (
                disvoice_protocol::ShareSource,
                disvoice_protocol::ShareAudio,
            ),
            PickError,
        >,
    ) -> Vec<Command> {
        let waiting = matches!(
            self.share.outgoing,
            Outgoing::Picker(PickerStage::Opening { .. })
        );
        let place = self.share.place.filter(|_| waiting);
        match (result, place) {
            (Ok((source, audio)), Some((server, _))) => {
                self.share.outgoing = Outgoing::Announcing { source, audio };
                let message = ClientMessage::StartShare { source, audio };
                vec![request(server, message, ShareRequest::Start)]
            }
            (Ok(_), None) => vec![Command::Share(ShareCommand::Discard)],
            (Err(error), _) if waiting => {
                self.share.outgoing = Outgoing::Idle;
                self.notice = match error {
                    PickError::Cancelled => None,
                    PickError::Unavailable(reason) => Some(Translated::new(|lang| {
                        ShareText::Unavailable(reason).text(lang)
                    })),
                    PickError::Gone => Some(ShareLabel::PickedSourceGone.translated()),
                    PickError::Minimized => Some(ShareLabel::PickedWindowMinimized.translated()),
                    PickError::Failed(why) => Some(Translated::new(|lang| {
                        ShareText::PickFailed(why.clone()).text(lang)
                    })),
                };
                Vec::new()
            }
            (Err(_), _) => Vec::new(),
        }
    }

    /// The outgoing share stops on our side: the server is notified.
    fn sending_stopped(&mut self, states: &dyn ServerStates, notice: Translated) -> Vec<Command> {
        let commands = self.stop_own_share(states);
        if !commands.is_empty() {
            self.notice = Some(notice);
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
        let mut commands = Vec::new();
        if watching {
            self.notice = Some(ShareLabel::WatchingLinkLost.translated());
            self.share.watched.retain(|_| false);
        }
        if filming {
            commands.extend(self.webcam_cut(states, WebcamLabel::LinkLost.translated()));
        }
        if sharing {
            // The one the others were counting on: said rather than the other.
            let notice = ShareLabel::SendingLinkLost.translated();
            commands.extend(self.sending_stopped(states, notice));
        }
        commands
    }

    /// After each action or event: `screen` session lost, what is received of
    /// the watched videos, then window place to keep if one closed.
    pub(super) fn share_reconcile(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let mut commands = self.close_lost_share(states);
        commands.extend(self.follow_videos(states));
        commands.extend(self.end_forbidden_preview(states));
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
            commands = self.stop_own_share(states);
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
        self.share.retries = 0;
        self.share.watched.retain(|_| false);
        self.share.follow.session_gone();
        commands.push(Command::Share(ShareCommand::Close));
        commands
    }
}

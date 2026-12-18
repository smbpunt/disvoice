//! Screen share: server responses (`ack`, refusal, `share_stopped`),
//! those of the engine's share chain, and alignment with the voice
//! (leaving voice closes the `screen` session).

use disvoice_protocol::{ChannelId, ClientMessage, ErrorCode, ShareStopReason, UserId};

use super::super::command::{Command, Purpose, ShareCommand, ShareRequest};
use super::super::states::ServerStates;
use super::super::time::TimeZoneChoice;
use super::AppModel;
use super::share::{MAX_RETRIES, Outgoing, PickerStage, ShareEvent, Watching, request};
use crate::i18n::{ConnectionText, Lang, ShareLabel, ShareText, Translated};
use crate::media::{PickError, SendState};
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;

/// Share of `sharer` in progress in `channel`?
pub(super) fn shares_in(state: &ServerState, channel: ChannelId, sharer: UserId) -> bool {
    state
        .shares()
        .iter()
        .any(|share| share.user_id == sharer && share.channel_id == channel)
}

/// Refus de `start_share` en clair (F118, F119).
fn start_refusal(error: &RequestError, zone: TimeZoneChoice, lang: Lang) -> String {
    let label = match error {
        RequestError::Rejected(ErrorCode::ShareLimitReached) => ShareLabel::LimitReached,
        RequestError::Rejected(ErrorCode::Forbidden) => ShareLabel::Forbidden,
        RequestError::Rejected(ErrorCode::InvalidState) => ShareLabel::JoinFirst,
        other => return ConnectionText::Request(other.clone(), zone).text(lang),
    };
    label.text(lang).to_owned()
}

/// Refus de `watch_share` en clair (F120).
fn watch_refusal(error: &RequestError, zone: TimeZoneChoice, lang: Lang) -> String {
    let label = match error {
        RequestError::Rejected(ErrorCode::NotFound) => ShareLabel::Ended,
        RequestError::Rejected(ErrorCode::InvalidState) => ShareLabel::JoinSharerVoice,
        other => return ConnectionText::Request(other.clone(), zone).text(lang),
    };
    label.text(lang).to_owned()
}

impl AppModel {
    /// Response to a request: those of the screen share count, `ack`
    /// included; for the others, only a refusal is returned here.
    pub(crate) fn request_answered(
        &mut self,
        server: ServerId,
        purpose: Purpose,
        result: Result<(), RequestError>,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let mut commands = match (purpose, result) {
            (Purpose::SendFiles(send), result) => self.files_posted(send, result),
            (Purpose::Gif(why), result) => self.gif_answered(server, why, result),
            (Purpose::Profile(part), result) => self.profile_answered(server, part, result),
            (Purpose::Share(why), Ok(())) => self.share_acked(server, why),
            (Purpose::Share(why), Err(error)) => self.share_failed(server, why, &error, states),
            (other, Err(error)) => self.request_refused(server, other, &error, states),
            (_, Ok(())) => Vec::new(),
        };
        commands.extend(self.share_reconcile(states));
        commands
    }

    /// `ack` of a share request.
    fn share_acked(&mut self, server: ServerId, why: ShareRequest) -> Vec<Command> {
        if self.share.place.map(|(at, _)| at) != Some(server) {
            return Vec::new();
        }
        match (why, &self.share.outgoing, self.share.watching) {
            (ShareRequest::Start, Outgoing::Announcing { source, audio }, _) => {
                self.share.outgoing = Outgoing::Live {
                    source: *source,
                    audio: *audio,
                    too_large: false,
                };
                vec![Command::Share(ShareCommand::Begin(server))]
            }
            (ShareRequest::Watch(wanted), _, Watching::Requested { sharer, .. })
                if wanted == sharer =>
            {
                self.share.watching = Watching::Viewing { sharer };
                vec![Command::Share(ShareCommand::View { server, sharer })]
            }
            // Request overtaken by another, but accepted: it is this
            // share that the server now sends, to resume if the
            // last request is refused.
            (ShareRequest::Watch(accepted), _, Watching::Requested { sharer, .. }) => {
                self.share.watching = Watching::Requested {
                    sharer,
                    previous: Some(accepted),
                };
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// Refusal or failure of a share request.
    fn share_failed(
        &mut self,
        server: ServerId,
        why: ShareRequest,
        error: &RequestError,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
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
            ShareRequest::Watch(sharer) => self.watch_refused(server, sharer, error, states),
            ShareRequest::Stop | ShareRequest::StopOther => {
                let reason = |lang| ConnectionText::Request(error.clone(), zone).text(lang);
                let text = Translated::new(|lang| ShareText::StopFailed(reason(lang)).text(lang));
                self.notice = Some(text);
                Vec::new()
            }
            ShareRequest::Unwatch => {
                tracing::debug!("unwatch_share without a response: {error}");
                Vec::new()
            }
        }
    }

    /// `watch_share` refused: the old share resumes if it is still there.
    fn watch_refused(
        &mut self,
        server: ServerId,
        wanted: UserId,
        error: &RequestError,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Watching::Requested { sharer, previous } = self.share.watching else {
            return Vec::new();
        };
        if sharer != wanted {
            return Vec::new();
        }
        let zone = self.zone;
        self.notice = Some(Translated::new(|lang| {
            ShareText::WatchFailed(watch_refusal(error, zone, lang)).text(lang)
        }));
        let channel = self.share.place.map(|(_, channel)| channel);
        let resumed = previous.filter(|previous| {
            let state = states.state(server);
            channel
                .zip(state)
                .is_some_and(|(channel, state)| shares_in(state, channel, *previous))
        });
        match resumed {
            Some(sharer) => {
                self.share.watching = Watching::Viewing { sharer };
                vec![Command::Share(ShareCommand::View { server, sharer })]
            }
            None => {
                self.unwatched();
                vec![Command::Share(ShareCommand::Unwatch)]
            }
        }
    }

    /// `share_stopped` (F124): one's own, or the one being watched.
    pub(super) fn share_stopped(
        &mut self,
        server: ServerId,
        sharer: UserId,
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
        if self.share.watching.sharer() == Some(sharer) {
            self.unwatched();
            commands.push(Command::Share(ShareCommand::Unwatch));
        }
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
            ShareEvent::ViewFailed(error) => self.view_failed(&error),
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

    fn view_failed(&mut self, error: &Translated) -> Vec<Command> {
        let Some((server, _)) = self.share.place else {
            return Vec::new();
        };
        if !matches!(self.share.watching, Watching::Viewing { .. }) {
            return Vec::new();
        }
        self.unwatched();
        self.notice = Some(Translated::new(|lang| {
            ShareText::ViewFailed(error.text(lang).to_owned()).text(lang)
        }));
        vec![
            Command::Share(ShareCommand::Unwatch),
            request(server, ClientMessage::UnwatchShare, ShareRequest::Unwatch),
        ]
    }

    /// `screen` session lost: the outgoing share stops (its threads left
    /// with the session), the watched share is requested again, at most
    /// [`MAX_RETRIES`] times in a row.
    fn session_lost(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let mut commands = Vec::new();
        if matches!(self.share.outgoing, Outgoing::Live { .. }) {
            let notice = ShareLabel::SendingLinkLost.translated();
            commands = self.sending_stopped(states, notice);
        }
        let (Some(sharer), Some((server, _))) = (self.share.watching.sharer(), self.share.place)
        else {
            return commands;
        };
        if self.share.retries < MAX_RETRIES {
            self.share.retries += 1;
            self.share.watching = Watching::Requested {
                sharer,
                previous: None,
            };
            commands.push(Command::Share(ShareCommand::RequestWatch {
                server,
                sharer,
            }));
        } else {
            self.unwatched();
            self.notice = Some(ShareLabel::WatchingLinkLost.translated());
            let message = ClientMessage::UnwatchShare;
            commands.push(request(server, message, ShareRequest::Unwatch));
        }
        commands
    }

    /// After each action or event: `screen` session lost, then
    /// share window place to keep if it closed.
    pub(super) fn share_reconcile(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let mut commands = self.close_lost_share(states);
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
        // Voice link dropped but place kept server side, joined: it
        // learns of the stop, otherwise the share would stay announced without an
        // image. Voice left or server offline: it already stopped it.
        let online = self.slot(place.0).is_some_and(super::Slot::is_online);
        let mut commands = if online && states.active_voice() == Some(place) {
            self.stop_own_share(states)
        } else {
            Vec::new()
        };
        self.share.place = None;
        self.share.outgoing = Outgoing::Idle;
        self.share.retries = 0;
        self.unwatched();
        commands.push(Command::Share(ShareCommand::Close));
        commands
    }
}

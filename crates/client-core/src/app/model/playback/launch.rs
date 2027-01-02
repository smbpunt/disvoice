//! What a launch became (F519, F520), and the text of the commands until
//! their request is known to have left.

use disvoice_protocol::{
    ClientMessage, ErrorCode, PlaybackEvent, PlaybackMedia, PlaybackRequest, ServerMessage,
};

use super::super::super::command::{Asked, Command};
use super::super::super::composer::before;
use super::super::super::playback::{ChannelFacts, PlaybackRefusal};
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::Place;
use crate::i18n::{ConnectionText, Notice, PlaybackText};
use crate::servers::{RequestError, ServerId};

/// Text of a command whose request may still not leave.
#[derive(Debug, Clone)]
pub(super) struct Written {
    ticket: u64,
    /// Chat it was written in.
    place: Place,
    text: String,
}

impl AppModel {
    pub(super) fn keep_written(&mut self, place: Place, text: String) -> u64 {
        let ticket = self.next_ticket();
        self.playback.written.push(Written {
            ticket,
            place,
            text,
        });
        ticket
    }

    /// The text of this command is no longer to be given back.
    pub(super) fn forget_written(&mut self, ticket: u64) {
        self.playback.written.retain(|kept| kept.ticket != ticket);
    }

    /// Launches from this chat, where it is shown as on its way until its
    /// answer; `text`: the command to give back if it never leaves.
    pub(super) fn launch(
        &mut self,
        chat: Place,
        start: PlaybackRequest,
        text: Option<String>,
    ) -> Command {
        let ticket = match text {
            Some(text) => self.keep_written(chat, text),
            None => self.next_ticket(),
        };
        self.playback.launching.push((ticket, chat));
        Command::Ask {
            server: chat.0,
            message: ClientMessage::Playback(start),
            asked: Asked::Launch(ticket),
        }
    }

    /// Is a launch from this chat still without an answer?
    pub(crate) fn launches_from(&self, chat: Place) -> bool {
        let mut launching = self.playback.launching.iter();
        launching.any(|(_, from)| *from == chat)
    }

    /// What a launch became (F519, F520): said to me alone.
    pub(in super::super) fn launch_answered(
        &mut self,
        server: ServerId,
        ticket: u64,
        result: &Result<ServerMessage, RequestError>,
        states: &dyn ServerStates,
    ) {
        self.playback.launching.retain(|(kept, _)| *kept != ticket);
        let said = match result {
            // It starts at once: its message in the chat says it (D7).
            Ok(ServerMessage::Playback(PlaybackEvent::PlaybackQueued {
                position,
                requested: 0 | 1,
                ..
            })) if position.get() == 0 => return self.settle_written(ticket, None),
            Ok(ServerMessage::Playback(PlaybackEvent::PlaybackQueued {
                position,
                added,
                requested,
                ..
            })) => PlaybackText::Queued {
                place: position.get(),
                added: added.get(),
                requested: u64::from(*requested),
            },
            Ok(ServerMessage::Playback(PlaybackEvent::PlaybackFailed { reason, .. })) => {
                PlaybackText::Failed(*reason)
            }
            Ok(other) => {
                tracing::warn!("launch: unexpected answer: {other:?}");
                return self.settle_written(ticket, None);
            }
            Err(error) => {
                self.settle_written(ticket, Some(error));
                let refused = self.launch_refused(server, error, states);
                self.tell(refused);
                return;
            }
        };
        self.settle_written(ticket, None);
        self.say(|_| &said);
    }

    /// A launch or a search refused before anything was looked up on YouTube:
    /// what changed since it was checked here, or else what the server says.
    pub(super) fn launch_refused(
        &self,
        server: ServerId,
        error: &RequestError,
        states: &dyn ServerStates,
    ) -> Notice {
        let voice = states.active_voice().filter(|(at, _)| *at == server);
        let known = states.state(server).zip(voice);
        let now = known.map_or(Err(PlaybackRefusal::NotInVoice), |(state, (_, channel))| {
            ChannelFacts::of(state, channel).may_launch(PlaybackMedia::Video)
        });
        let refusal = match (error, now) {
            (RequestError::Rejected(_), Err(refusal)) => Some(refusal),
            (RequestError::Rejected(ErrorCode::Forbidden), Ok(())) => {
                Some(PlaybackRefusal::NotAllowed)
            }
            (_, Ok(()) | Err(_)) => None,
        };
        let zone = self.zone;
        Notice::new(|lang| match refusal {
            Some(refusal) => PlaybackText::Refused(refusal),
            None => {
                let reason = ConnectionText::Request(error.clone(), zone).text(lang);
                PlaybackText::LaunchRefused(reason)
            }
        })
    }

    /// The command is forgotten; its text comes back if it never left.
    pub(super) fn settle_written(&mut self, ticket: u64, error: Option<&RequestError>) {
        let written = &mut self.playback.written;
        let Some(at) = written.iter().position(|kept| kept.ticket == ticket) else {
            return;
        };
        let Written { place, text, .. } = written.swap_remove(at);
        if !error.is_some_and(never_left) {
            return;
        }
        if self.current() == Some(place) {
            self.composer.give_back_text(&text, &mut self.revisions);
        } else {
            let kept = self.drafts.entry(place).or_default();
            *kept = before(&text, kept);
        }
    }
}

/// Was nothing sent?
pub(super) fn never_left(error: &RequestError) -> bool {
    match error {
        RequestError::UnknownServer
        | RequestError::NotConnected
        | RequestError::StillRunning
        | RequestError::Reserved
        | RequestError::Inconsistent
        | RequestError::UnknownValue => true,
        RequestError::Interrupted | RequestError::Rejected(_) => false,
    }
}

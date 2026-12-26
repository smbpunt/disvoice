//! Commands written in the chat (F514, F516, F529): read by the composer,
//! checked here, sent as requests. Nothing is published. The text goes once
//! something is sent, and stays, with the reason under it, when nothing is.

use std::time::Duration;

use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, PlaybackAction, PlaybackEntry, PlaybackEvent,
    PlaybackRequest, PlaybackTarget, ServerMessage, YoutubeLink,
};

use super::super::super::command::{Asked, Command, Purpose};
use super::super::super::composer::before;
use super::super::super::composer::command::{ChatCommand, CommandWord, SeekTo, Wanted};
use super::super::super::playback::{self, ChannelFacts, PlaybackRefusal};
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::Place;
use crate::i18n::{ConnectionText, PlaybackText, Translated};
use crate::servers::{RequestError, ServerId};
use crate::state::{PlaceInfo, ServerState};

/// Text of a command whose request may still not leave.
#[derive(Debug, Clone)]
pub(super) struct Written {
    ticket: u64,
    /// Chat it was written in.
    place: Place,
    text: String,
}

/// What a command does.
enum Effect {
    Send(PlaybackRequest),
    Launch(PlaybackRequest),
    OpenQueue(Place),
}

impl AppModel {
    /// Enter in a chat: `None` if the draft is an ordinary message.
    pub(in super::super) fn send_command(
        &mut self,
        place: Place,
        states: &dyn ServerStates,
    ) -> Option<Vec<Command>> {
        if self.attached.has_files(place) {
            return None;
        }
        let command = self.composer.command()?;
        let effect = command.map_err(PlaybackText::Fault).and_then(|command| {
            self.effect(place, &command, states)
                .map_err(PlaybackText::Refused)
        });
        let effect = match effect {
            Ok(effect) => effect,
            Err(why) => {
                self.composer
                    .command_refused(Translated::new(|lang| why.text(lang)));
                return Some(Vec::new());
            }
        };
        let text = self.composer.command_sent(&mut self.revisions);
        let server = place.0;
        Some(match effect {
            Effect::OpenQueue(of) => self.open_queue(of, states),
            Effect::Send(request) => {
                let ticket = self.keep_written(place, text);
                vec![order(server, request, Some(ticket))]
            }
            Effect::Launch(request) => vec![Command::Ask {
                server,
                message: ClientMessage::Playback(request),
                asked: Asked::Launch(self.keep_written(place, text)),
            }],
        })
    }

    fn keep_written(&mut self, place: Place, text: String) -> u64 {
        let ticket = self.next_ticket();
        self.playback.written.push(Written {
            ticket,
            place,
            text,
        });
        ticket
    }

    /// Number of a request whose answer is awaited.
    pub(super) fn next_ticket(&mut self) -> u64 {
        self.playback.ticket += 1;
        self.playback.ticket
    }

    /// Is the draft of this chat a command, whatever follows its word? Its
    /// `@` and `:` then offer nothing.
    pub(crate) fn writes_command(&self, place: Place) -> bool {
        !self.attached.has_files(place) && self.composer.command().is_some()
    }

    /// The commands I may write in this chat, `voice` being the active voice
    /// all servers combined (F529).
    pub(crate) fn offered_commands(
        &self,
        place: Place,
        state: &ServerState,
        voice: Option<Place>,
    ) -> Vec<CommandWord> {
        if self.attached.has_files(place) {
            return Vec::new();
        }
        let channel = channel_of(place, state, voice);
        channel.map_or_else(
            |_| Vec::new(),
            |channel| ChannelFacts::of(state, channel).offered(),
        )
    }

    /// The same, of the displayed chat.
    pub(in super::super) fn commands_here(&self, states: &dyn ServerStates) -> Vec<CommandWord> {
        let offered = self.current().and_then(|place| {
            let state = states.state(place.0)?;
            Some(self.offered_commands(place, state, states.active_voice()))
        });
        offered.unwrap_or_default()
    }

    fn effect(
        &self,
        place: Place,
        command: &ChatCommand,
        states: &dyn ServerStates,
    ) -> Result<Effect, PlaybackRefusal> {
        let (server, text_channel_id) = place;
        let state = states.state(server).ok_or(PlaybackRefusal::NotInVoice)?;
        let channel_id = channel_of(place, state, states.active_voice())?;
        let facts = ChannelFacts::of(state, channel_id);
        facts.check(command.word())?;
        Ok(Effect::Send(match command {
            ChatCommand::Launch(media, wanted) => {
                return Ok(Effect::Launch(PlaybackRequest::StartPlayback {
                    text_channel_id,
                    media: *media,
                    target: target(wanted, &facts)?,
                }));
            }
            ChatCommand::Queue => return Ok(Effect::OpenQueue((server, channel_id))),
            ChatCommand::Stop => PlaybackRequest::StopPlayback { channel_id },
            ChatCommand::Clear => PlaybackRequest::ClearPlaybackQueue { channel_id },
            ChatCommand::Volume(volume) => PlaybackRequest::SetPlaybackVolume {
                channel_id,
                volume: *volume,
            },
            ChatCommand::Remove(number) => PlaybackRequest::ControlPlayback {
                entry_id: numbered(&facts, *number)?.entry_id,
                action: PlaybackAction::Remove,
            },
            ChatCommand::Pause
            | ChatCommand::Resume
            | ChatCommand::Seek(_)
            | ChatCommand::Skip
            | ChatCommand::Speed(_) => self.on_current(&facts, command)?,
        }))
    }

    /// An action on the item that plays, from where it is now.
    fn on_current(
        &self,
        facts: &ChannelFacts<'_>,
        command: &ChatCommand,
    ) -> Result<PlaybackRequest, PlaybackRefusal> {
        let playing = facts.controlled()?;
        let now = self.storage.clock.now();
        let here = playback::position(&playing.clock, playing.entry.duration_ms, now);
        // Always there: the position is cut to the bound of its type.
        let action = action_at(command, here).ok_or(PlaybackRefusal::NothingPlays)?;
        Ok(PlaybackRequest::ControlPlayback {
            entry_id: playing.entry.entry_id,
            action,
        })
    }

    /// What a launch became (F519, F520): said to me alone.
    pub(in super::super) fn launch_answered(
        &mut self,
        server: ServerId,
        ticket: u64,
        result: &Result<ServerMessage, RequestError>,
        states: &dyn ServerStates,
    ) {
        let said = match result {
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
                self.notice = Some(self.launch_refused(server, error, states));
                return;
            }
        };
        self.settle_written(ticket, None);
        self.notice = Some(Translated::new(|lang| said.text(lang)));
    }

    /// Refused before anything was looked up on YouTube: what changed since
    /// it was checked here, or else what the server says.
    fn launch_refused(
        &self,
        server: ServerId,
        error: &RequestError,
        states: &dyn ServerStates,
    ) -> Translated {
        let voice = states.active_voice().filter(|(at, _)| *at == server);
        let known = states.state(server).zip(voice);
        let now = known.map_or(Err(PlaybackRefusal::NotInVoice), |(state, (_, channel))| {
            ChannelFacts::of(state, channel).check(CommandWord::Watch)
        });
        let refusal = match (error, now) {
            (RequestError::Rejected(_), Err(refusal)) => Some(refusal),
            (RequestError::Rejected(ErrorCode::Forbidden), Ok(())) => {
                Some(PlaybackRefusal::NotAllowed)
            }
            (_, Ok(()) | Err(_)) => None,
        };
        let zone = self.zone;
        Translated::new(|lang| match refusal {
            Some(refusal) => PlaybackText::Refused(refusal).text(lang),
            None => {
                let reason = ConnectionText::Request(error.clone(), zone).text(lang);
                PlaybackText::LaunchRefused(reason).text(lang)
            }
        })
    }

    /// Answer to a request that holds for everyone: a refusal is said, and
    /// the slider that sent it shows what is true again.
    pub(in super::super) fn playback_order_answered(
        &mut self,
        ticket: Option<u64>,
        result: Result<(), RequestError>,
    ) {
        if let Some(ticket) = ticket {
            self.forget_released(ticket);
            self.settle_written(ticket, result.as_ref().err());
        }
        let Err(error) = result else {
            return;
        };
        let zone = self.zone;
        self.notice = Some(Translated::new(|lang| {
            let said = match &error {
                RequestError::Rejected(ErrorCode::Forbidden) => {
                    PlaybackText::Refused(PlaybackRefusal::NoControl)
                }
                error => PlaybackText::ActionRefused(
                    ConnectionText::Request(error.clone(), zone).text(lang),
                ),
            };
            said.text(lang)
        }));
    }

    /// The command is forgotten; its text comes back if it never left.
    fn settle_written(&mut self, ticket: u64, error: Option<&RequestError>) {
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
fn never_left(error: &RequestError) -> bool {
    match error {
        RequestError::UnknownServer
        | RequestError::NotConnected
        | RequestError::StillRunning
        | RequestError::Reserved
        | RequestError::Inconsistent => true,
        RequestError::Interrupted | RequestError::Rejected(_) => false,
    }
}

/// A request that holds for everyone: its refusal is said.
pub(super) fn order(server: ServerId, request: PlaybackRequest, ticket: Option<u64>) -> Command {
    Command::Request {
        server,
        message: ClientMessage::Playback(request),
        purpose: Purpose::PlaybackOrder(ticket),
    }
}

/// What a command does to the item that plays, everybody being at `here`;
/// `None` for the others.
fn action_at(command: &ChatCommand, here: Duration) -> Option<PlaybackAction> {
    Some(match command {
        ChatCommand::Pause => PlaybackAction::Pause {
            position_ms: playback::sent(here)?,
        },
        ChatCommand::Resume => PlaybackAction::Resume {
            position_ms: playback::sent(here)?,
        },
        ChatCommand::Seek(to) => PlaybackAction::Seek {
            position_ms: playback::sent(match to {
                SeekTo::At(there) => *there,
                SeekTo::Forward(by) => here.saturating_add(*by),
                SeekTo::Back(by) => here.saturating_sub(*by),
            })?,
        },
        ChatCommand::Skip => PlaybackAction::Skip,
        ChatCommand::Speed(speed) => PlaybackAction::SetSpeed { speed: *speed },
        ChatCommand::Launch(..)
        | ChatCommand::Remove(_)
        | ChatCommand::Volume(_)
        | ChatCommand::Queue
        | ChatCommand::Stop
        | ChatCommand::Clear => return None,
    })
}

/// The voice channel a command of this chat acts on (F516): mine, on the same
/// server, from any channel but not from a conversation.
pub(super) fn channel_of(
    (server, chat): Place,
    state: &ServerState,
    voice: Option<Place>,
) -> Result<ChannelId, PlaybackRefusal> {
    match state.place(chat) {
        Some(PlaceInfo::Channel(_)) => {}
        Some(PlaceInfo::Conversation(_)) | None => return Err(PlaybackRefusal::InConversation),
    }
    // The one the server knows too: joining, I am not there yet.
    let channel = state.active_voice_channel();
    channel
        .filter(|channel| voice == Some((server, *channel)))
        .ok_or(PlaybackRefusal::NotInVoice)
}

/// A title is searched for by the music program, its results shown over the
/// composer: with them, it stops being refused here (F517). A playlist needs
/// the program too (F546).
fn target(wanted: &Wanted, facts: &ChannelFacts<'_>) -> Result<PlaybackTarget, PlaybackRefusal> {
    match wanted {
        Wanted::Link(YoutubeLink::Video(video_id)) => Ok(PlaybackTarget::Video {
            video_id: video_id.clone(),
        }),
        Wanted::Link(YoutubeLink::Playlist(playlist_id)) => {
            facts.music().map(|()| PlaybackTarget::Playlist {
                playlist_id: playlist_id.clone(),
            })
        }
        Wanted::Title(_) => Err(PlaybackRefusal::Unavailable),
    }
}

/// The item of this number in the queue, from 1, if I control it.
fn numbered<'a>(
    facts: &ChannelFacts<'a>,
    number: usize,
) -> Result<&'a PlaybackEntry, PlaybackRefusal> {
    let entry = number.checked_sub(1).and_then(|at| facts.queue.get(at));
    let entry = entry.ok_or(PlaybackRefusal::NoSuchNumber(number))?;
    if facts.controls(entry) {
        Ok(entry)
    } else {
        Err(PlaybackRefusal::NoControl)
    }
}

//! Commands written in the chat (F514 to F517, F529): read by the composer,
//! checked here, sent as requests. Nothing is published. The text goes once
//! something is sent, and stays, with the reason under it, when nothing is.

use std::time::Duration;

use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, FeatureState, PlaybackAction, PlaybackEntry,
    PlaybackMedia, PlaybackRequest, PlaybackSearch, PlaybackTarget, YoutubeLink,
};

use super::super::super::command::{Command, Purpose};
use super::super::super::composer::command::{Action, ChatCommand, CommandWord, SeekTo, Wanted};
use super::super::super::playback::{self, ChannelFacts, PlaybackRefusal};
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::{Place, QueueOf};
use crate::i18n::{ConnectionText, PlaybackText, Translated};
use crate::servers::{RequestError, ServerId};
use crate::state::{PlaceInfo, ServerState};

/// What a command does.
enum Effect {
    Send(PlaybackRequest),
    Launch(PlaybackRequest),
    /// Search this title, to launch one of its results in this voice channel.
    Search(PlaybackMedia, PlaybackSearch, ChannelId),
    OpenQueue(QueueOf),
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
        let music = states
            .state(place.0)
            .map_or(FeatureState::Disabled, |state| state.features().music);
        let fault = |fault| PlaybackText::Fault(fault, music);
        let effect = command.map_err(fault).and_then(|command| {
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
            Effect::Launch(request) => vec![self.launch(place, request, Some(text))],
            Effect::Search(media, title, channel) => {
                vec![self.search(place, (server, channel), (media, title), text)]
            }
        })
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
        match command {
            ChatCommand::Launch(media, wanted) => {
                facts.may_launch(*media)?;
                let link = match wanted {
                    Wanted::Title(title) => {
                        facts.music_program()?;
                        return Ok(Effect::Search(*media, title.clone(), channel_id));
                    }
                    Wanted::Link(link) => link,
                };
                Ok(Effect::Launch(PlaybackRequest::StartPlayback {
                    text_channel_id,
                    media: *media,
                    target: target(link, &facts)?,
                }))
            }
            ChatCommand::Act(named, action) => {
                let media = facts.aim(action.word(), *named)?;
                self.act_on(((server, channel_id), media), *action, &facts)
            }
        }
    }

    /// An action on the music or on the video of this channel, and on nothing
    /// of the other (F521).
    fn act_on(
        &self,
        ((server, channel_id), media): QueueOf,
        action: Action,
        facts: &ChannelFacts<'_>,
    ) -> Result<Effect, PlaybackRefusal> {
        Ok(Effect::Send(match action {
            Action::Queue => return Ok(Effect::OpenQueue(((server, channel_id), media))),
            Action::Stop => PlaybackRequest::StopPlayback { channel_id, media },
            Action::Clear => PlaybackRequest::ClearPlaybackQueue { channel_id, media },
            Action::Remove(number) => PlaybackRequest::ControlPlayback {
                entry_id: numbered(facts, media, number)?.entry_id,
                action: PlaybackAction::Remove,
            },
            Action::Pause | Action::Resume | Action::Seek(_) | Action::Skip | Action::Speed(_) => {
                let playing = facts.controlled(media)?;
                let now = self.storage.clock.now();
                let here = playback::position(&playing.clock, playing.entry.duration_ms, now);
                // Always there: the position is cut to the bound of its type.
                let action =
                    action_at(action, here).ok_or(PlaybackRefusal::NothingPlays(Some(media)))?;
                PlaybackRequest::ControlPlayback {
                    entry_id: playing.entry.entry_id,
                    action,
                }
            }
        }))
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
fn action_at(action: Action, here: Duration) -> Option<PlaybackAction> {
    Some(match action {
        Action::Pause => PlaybackAction::Pause {
            position_ms: playback::sent(here)?,
        },
        Action::Resume => PlaybackAction::Resume {
            position_ms: playback::sent(here)?,
        },
        Action::Seek(to) => PlaybackAction::Seek {
            position_ms: playback::sent(match to {
                SeekTo::At(there) => there,
                SeekTo::Forward(by) => here.saturating_add(by),
                SeekTo::Back(by) => here.saturating_sub(by),
            })?,
        },
        Action::Skip => PlaybackAction::Skip,
        Action::Speed(speed) => PlaybackAction::SetSpeed { speed },
        Action::Remove(_) | Action::Queue | Action::Stop | Action::Clear => return None,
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

/// What a link launches; a playlist needs the music program (F546).
fn target(link: &YoutubeLink, facts: &ChannelFacts<'_>) -> Result<PlaybackTarget, PlaybackRefusal> {
    match link {
        YoutubeLink::Video(video_id) => Ok(PlaybackTarget::Video {
            video_id: video_id.clone(),
        }),
        YoutubeLink::Playlist(playlist_id) => {
            facts.music_program().map(|()| PlaybackTarget::Playlist {
                playlist_id: playlist_id.clone(),
            })
        }
    }
}

/// The item of this number in this queue, from 1, if I control it.
fn numbered<'a>(
    facts: &ChannelFacts<'a>,
    media: PlaybackMedia,
    number: usize,
) -> Result<&'a PlaybackEntry, PlaybackRefusal> {
    let waiting = number
        .checked_sub(1)
        .and_then(|at| facts.queue(media).get(at));
    let entry = waiting.ok_or(PlaybackRefusal::NoSuchNumber(number))?;
    if facts.controls(entry) {
        Ok(entry)
    } else {
        Err(PlaybackRefusal::NoControl)
    }
}

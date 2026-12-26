//! A title searched for after `!play` or `!watch` (F517): its results are
//! offered over the composer, to me alone, and the one I choose is launched as
//! a link would be. There is one search at a time: it ends with the chat it
//! was written in and with the voice channel it was for, and an answer that
//! comes after says nothing.

use disvoice_protocol::{
    ClientMessage, PlaybackEvent, PlaybackMedia, PlaybackRequest, PlaybackResult, PlaybackSearch,
    PlaybackTarget, ServerMessage,
};

use super::super::super::command::{Asked, Command};
use super::super::super::composer::Arrow;
use super::super::super::composer::command::CommandWord;
use super::super::super::playback::{ChannelFacts, PlaybackRefusal};
use super::super::super::states::ServerStates;
use super::super::{AppModel, Slot};
use super::Place;
use super::commands::channel_of;
use crate::i18n::{PlaybackText, Translated};
use crate::servers::{RequestError, ServerId};

/// A title searched for.
#[derive(Debug, Clone)]
pub(crate) struct Search {
    /// Number of its command.
    pub(crate) ticket: u64,
    /// Chat it was written in, where the note will go.
    pub(crate) chat: Place,
    /// Voice channel it is for.
    voice: Place,
    media: PlaybackMedia,
    pub(crate) title: PlaybackSearch,
    /// The command as it was written.
    written: String,
    /// The results, the best first, never empty; `None`: awaited.
    pub(crate) found: Option<Found>,
}

/// Results of a search, and the one the arrows chose.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    pub(crate) results: Vec<PlaybackResult>,
    pub(crate) selected: usize,
}

impl Found {
    /// The one after the last is the first.
    fn step(&mut self, arrow: Arrow) {
        let last = self.results.len().saturating_sub(1);
        self.selected = match arrow {
            Arrow::Up => self.selected.checked_sub(1).unwrap_or(last),
            Arrow::Down if self.selected >= last => 0,
            Arrow::Down => self.selected + 1,
        };
    }
}

impl AppModel {
    /// Searches this title, in place of the search before.
    pub(super) fn search(
        &mut self,
        chat: Place,
        voice: Place,
        (media, title): (PlaybackMedia, PlaybackSearch),
        written: String,
    ) -> Command {
        let ticket = self.keep_written(chat, written.clone());
        let text = title.clone();
        self.playback.search = Some(Search {
            ticket,
            chat,
            voice,
            media,
            title,
            written,
            found: None,
        });
        Command::Ask {
            server: chat.0,
            message: ClientMessage::Playback(PlaybackRequest::SearchPlayback { text }),
            asked: Asked::Search(ticket),
        }
    }

    /// The results, or why there are none.
    pub(in super::super) fn search_answered(
        &mut self,
        server: ServerId,
        ticket: u64,
        result: &Result<ServerMessage, RequestError>,
        states: &dyn ServerStates,
    ) {
        self.settle_written(ticket, result.as_ref().err());
        let search = self.playback.search.take_if(|now| now.ticket == ticket);
        let Some(mut search) = search else {
            return;
        };
        let said = match result {
            Ok(ServerMessage::Playback(PlaybackEvent::PlaybackSearchResults {
                results, ..
            })) => {
                let results = results.as_slice().to_vec();
                if !results.is_empty() {
                    let selected = 0;
                    search.found = Some(Found { results, selected });
                    self.playback.search = Some(search);
                    return;
                }
                PlaybackText::NothingFound(search.title.to_string())
            }
            Ok(ServerMessage::Playback(PlaybackEvent::PlaybackFailed { reason, .. })) => {
                PlaybackText::Failed(*reason)
            }
            Ok(other) => {
                tracing::warn!("search: unexpected answer: {other:?}");
                return;
            }
            Err(error) => {
                self.notice = Some(self.launch_refused(server, error, states));
                return;
            }
        };
        self.notice = Some(Translated::new(|lang| said.text(lang)));
    }

    /// Launches this result of this search; refused, the list stays and the
    /// reason is said.
    pub(super) fn pick_result(
        &mut self,
        ticket: u64,
        rank: usize,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let search = self.playback.search.as_ref();
        let Some(search) = search.filter(|search| search.ticket == ticket) else {
            return Vec::new();
        };
        let results = search.found.as_ref().map(|found| &found.results);
        let Some(chosen) = results.and_then(|results| results.get(rank)) else {
            return Vec::new();
        };
        let (chat, media) = (search.chat, search.media);
        let video_id = chosen.video_id.clone();
        if let Err(refusal) = self.may_pick(chat, media, states) {
            let said = PlaybackText::Refused(refusal);
            self.notice = Some(Translated::new(|lang| said.text(lang)));
            return Vec::new();
        }
        let written = search.written.clone();
        self.playback.search = None;
        let start = PlaybackRequest::StartPlayback {
            text_channel_id: chat.1,
            media,
            target: PlaybackTarget::Video { video_id },
        };
        vec![self.launch(chat, start, Some(written))]
    }

    /// What was allowed when the title was written may no longer be.
    fn may_pick(
        &self,
        chat: Place,
        media: PlaybackMedia,
        states: &dyn ServerStates,
    ) -> Result<(), PlaybackRefusal> {
        let state = states.state(chat.0);
        let online = self.slot(chat.0).is_some_and(Slot::is_online);
        let state = state.filter(|_| online).ok_or(PlaybackRefusal::Offline)?;
        let channel = channel_of(chat, state, states.active_voice())?;
        ChannelFacts::of(state, channel).check(match media {
            PlaybackMedia::Music => CommandWord::Play,
            PlaybackMedia::Video => CommandWord::Watch,
        })
    }

    /// Do the arrows and Enter go to the results over this chat? Only while
    /// nothing is written or attached: Enter sends that first.
    pub(crate) fn results_take_keys(&self, chat: Place) -> bool {
        let search = self.playback.search.as_ref();
        search.is_some_and(|search| search.chat == chat && search.found.is_some())
            && self.composer.is_idle()
            && !self.attached.has_files(chat)
    }

    /// Enter on the results; `None` when they do not take it.
    pub(in super::super) fn pick_selected(
        &mut self,
        states: &dyn ServerStates,
    ) -> Option<Vec<Command>> {
        self.chat_shown(states)
            .filter(|chat| self.results_take_keys(*chat))?;
        let search = self.playback.search.as_ref()?;
        let (ticket, rank) = (search.ticket, search.found.as_ref()?.selected);
        Some(self.pick_result(ticket, rank, states))
    }

    /// Arrow in the results; `false` when they do not take it.
    pub(in super::super) fn search_arrow(
        &mut self,
        arrow: Arrow,
        states: &dyn ServerStates,
    ) -> bool {
        let shown = self.chat_shown(states);
        if !shown.is_some_and(|chat| self.results_take_keys(chat)) {
            return false;
        }
        let search = self.playback.search.as_mut();
        let Some(found) = search.and_then(|search| search.found.as_mut()) else {
            return false;
        };
        found.step(arrow);
        true
    }

    /// Escape in the displayed chat: the results of a title close first, then
    /// the edit of a message, then the reply.
    pub(in super::super) fn cancel_in_chat(&mut self) {
        if self.close_results() || self.composer.cancel_edit(&mut self.revisions) {
            return;
        }
        self.composer.cancel_reply();
    }

    /// Closes the results, or gives up the search; `false` without any.
    pub(super) fn close_results(&mut self) -> bool {
        let Some(search) = self.playback.search.take() else {
            return false;
        };
        self.forget_written(search.ticket);
        true
    }

    /// After each action or event: the search ends with its chat, and with the
    /// voice channel it was for.
    pub(super) fn settle_search(&mut self, states: &dyn ServerStates) {
        let (chat, voice) = (self.current(), states.active_voice());
        let search = &mut self.playback.search;
        search.take_if(|search| Some(search.chat) != chat || Some(search.voice) != voice);
    }
}

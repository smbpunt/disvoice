//! Right column of a server (F183): the online members, the list
//! of pinned messages of the displayed chat (F218), the results of a search
//! in this server (F222), the queue of a voice channel (F528) or the card of its
//! music (F527), only one at a time, according to the model's state.

use super::super::model::{AppModel, Slot};
use super::super::states::ServerStates;
use super::music_card::{self, MusicCardView};
use super::pins::{self, PinsView};
use super::queue::{self, QueueView};
use super::search::{self, SearchView};
use crate::state::ServerState;

/// What the right column shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SideView {
    /// The online members, [`ServerView::members`](super::ServerView::members).
    Members,
    /// The list of pinned messages of the displayed chat.
    Pins(PinsView),
    /// The results of a search in this server. Boxed: much larger than
    /// the other variants.
    Search(Box<SearchView>),
    /// A queue of a voice channel (F528).
    Queue(Box<QueueView>),
    /// The card of the music of a voice channel (F527), while a video is
    /// watched in the call when it was opened.
    Music(Box<MusicCardView>),
}

/// Right column of the displayed server: the pinned list if it
/// is open on its chat, the results of a search started in this
/// server, otherwise the members.
pub(super) fn view(
    model: &AppModel,
    slot: &Slot,
    state: &ServerState,
    states: &dyn ServerStates,
) -> SideView {
    let voice = states.active_voice();
    let queue = model.side.shown.queue();
    if let Some(of) = queue.filter(|((server, _), _)| *server == slot.id)
        && let Some(queue) = queue::view(model, states, of)
    {
        return SideView::Queue(Box::new(queue));
    }
    let music = model.side.shown.music();
    if let Some(place) = music.filter(|(server, _)| *server == slot.id)
        && let Some(card) = music_card::closable(model, states, place)
    {
        return SideView::Music(Box::new(card));
    }
    let chat = slot.channel.map(|channel| (slot.id, channel));
    if let Some(panel) = model.side.shown.pins()
        && Some(panel.place()) == chat
    {
        return SideView::Pins(pins::list(model, panel, (state, voice)));
    }
    match model.side.shown.search() {
        Some(panel) if panel.server() == slot.id => {
            SideView::Search(Box::new(search::list(model, panel, (state, voice))))
        }
        Some(_) | None => SideView::Members,
    }
}

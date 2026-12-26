//! Right column of a server (F183): the online members, the list
//! of pinned messages of the displayed chat (F218), the results of a search
//! in this server (F222) or the queue of a voice channel (F528), only one at a
//! time, according to the model's state.

use super::super::model::{AppModel, Slot};
use super::super::states::ServerStates;
use super::banner::{self, QueueView};
use super::pins::{self, PinsView};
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
    /// The queue of a voice channel (F528).
    Queue(Box<QueueView>),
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
    let queue = model.side.shown.queue();
    if let Some(place) = queue.filter(|(server, _)| *server == slot.id)
        && let Some(queue) = banner::queue(model, states, place)
    {
        return SideView::Queue(Box::new(queue));
    }
    let chat = slot.channel.map(|channel| (slot.id, channel));
    if let Some(panel) = model.side.shown.pins()
        && Some(panel.place()) == chat
    {
        return SideView::Pins(pins::list(model, panel, state));
    }
    match model.side.shown.search() {
        Some(panel) if panel.server() == slot.id => {
            SideView::Search(Box::new(search::list(model, panel, state)))
        }
        Some(_) | None => SideView::Members,
    }
}

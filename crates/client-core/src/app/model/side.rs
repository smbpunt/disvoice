//! Right column of a server (F183): what it shows is a model state,
//! the online members, the pinned list of the displayed chat
//! (F218), the results of a search (F222), a queue of a voice channel (F528) or
//! the card of its music (F527), only one at a time.

use disvoice_protocol::ChannelId;

use super::AppModel;
use super::pins::{PinMemory, PinsPanel};
use super::playback::{Place, QueueOf};
use super::search::{SearchMemory, SearchPanel};
use crate::servers::ServerId;

/// Right column and what the model follows of the pinned and of the
/// search.
#[derive(Debug, Clone, Default)]
pub(crate) struct SideColumn {
    /// What the column shows.
    pub(crate) shown: Side,
    /// Pinned pages awaited and pin lines (F218, F219).
    pub(crate) pins: PinMemory,
    /// Search bar and result requests on their way (F220).
    pub(crate) search: SearchMemory,
}

/// What the right column shows.
#[derive(Debug, Clone, Default)]
pub(crate) enum Side {
    /// Les membres en ligne (F183).
    #[default]
    Members,
    /// The pinned list of a chat (F218).
    Pins(Box<PinsPanel>),
    /// The results of a search in a server (F222).
    Search(Box<SearchPanel>),
    /// The music, or the videos, that wait in a voice channel (F528).
    Queue(QueueOf),
    /// The card of the music of a voice channel, opened while a video is watched
    /// in the call (F527, F533).
    Music(Place),
}

impl Side {
    /// Pinned list open.
    pub(crate) fn pins(&self) -> Option<&PinsPanel> {
        match self {
            Side::Pins(panel) => Some(panel),
            Side::Members | Side::Search(_) | Side::Queue(_) | Side::Music(_) => None,
        }
    }

    /// The queue that is open.
    pub(crate) fn queue(&self) -> Option<QueueOf> {
        match self {
            Side::Queue(of) => Some(*of),
            Side::Members | Side::Pins(_) | Side::Search(_) | Side::Music(_) => None,
        }
    }

    /// The card of the music that is open there.
    pub(crate) fn music(&self) -> Option<Place> {
        match self {
            Side::Music(place) => Some(*place),
            Side::Members | Side::Pins(_) | Side::Search(_) | Side::Queue(_) => None,
        }
    }

    /// Pinned list open, to modify.
    pub(super) fn pins_mut(&mut self) -> Option<&mut PinsPanel> {
        match self {
            Side::Pins(panel) => Some(panel),
            Side::Members | Side::Search(_) | Side::Queue(_) | Side::Music(_) => None,
        }
    }

    /// Recherche ouverte.
    pub(crate) fn search(&self) -> Option<&SearchPanel> {
        match self {
            Side::Search(panel) => Some(panel),
            Side::Members | Side::Pins(_) | Side::Queue(_) | Side::Music(_) => None,
        }
    }

    /// Search open, to modify.
    pub(super) fn search_mut(&mut self) -> Option<&mut SearchPanel> {
        match self {
            Side::Search(panel) => Some(panel),
            Side::Members | Side::Pins(_) | Side::Queue(_) | Side::Music(_) => None,
        }
    }
}

impl AppModel {
    /// Shows `side` in the column. Search results that
    /// disappear this way take with them the bar text and the chosen
    /// scope (F220).
    pub(super) fn show_side(&mut self, side: Side) {
        if self.side.shown.search().is_some() && side.search().is_none() {
            self.search_closed();
        }
        self.side.shown = side;
    }

    /// The thread moves to another chat (other channel, other server, call
    /// view), or to the same one reloaded (reconnection, refreshed view): the
    /// pinned list of another chat closes and the column goes back
    /// to the members (F218). The thread's pin lines disappear
    /// with it (F219).
    pub(super) fn side_follows(&mut self, shown: Option<(ServerId, ChannelId)>) {
        if self
            .side
            .shown
            .pins()
            .is_some_and(|panel| Some(panel.place()) != shown)
        {
            self.show_side(Side::Members);
        }
        self.side.pins.thread_changed();
    }

    /// Search results stay as long as one does not move to
    /// another server (F222), whatever it shows (chat, call view,
    /// offline). The bar belongs to the server it was typed in: another
    /// server gets it empty, even with no results shown (F220).
    pub(super) fn search_follows_server(&mut self) {
        let other = self.selected();
        if self
            .side
            .shown
            .search()
            .is_some_and(|panel| other.is_some_and(|server| server != panel.server()))
        {
            self.show_side(Side::Members);
        }
        self.search_bar_follows(other);
    }
}

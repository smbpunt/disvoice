//! GIF library of the server, model side (F250 to F252, F254): the list
//! shown by the "GIF" tab of the composer's picker or by the "GIF" tab of
//! the admin menu, its pages asked one at a time, the thumbnails and the
//! GIF under the pointer, the imports of an admin.
//!
//! The client shows only what the server gives (name, size, thumbnail)
//! and names a GIF by its opaque identifier: it never knows where a GIF
//! comes from, and never holds a limit alone (the server judges the right
//! to send files, the quotas and the state of the library).

mod admin;
mod fetch;
mod imports;
pub(crate) mod pictures;
mod send;

use disvoice_protocol::{ErrorCode, GifCursor, GifItem, GifLibraryState, Role, SearchQuery};
use disvoice_text::Query;

use super::AppModel;
use crate::app::command::Command;
use crate::app::intent::{AdminTab, GifIntent};
use crate::app::panels::Panel;
use crate::app::reactions::PickerTarget;
use crate::app::states::ServerStates;
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;
use crate::state::draft_files::may_attach;
pub(crate) use fetch::Fetcher;
pub(crate) use imports::{ImportStage, Imports};
pub(crate) use pictures::GifPictures;

/// Request on the GIF library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GifRequest {
    /// `send_gif` (F250) in `channel`, as a reply to `reply_to`: accepted,
    /// the strip and the picker go; refused, they stay and the banner
    /// says why.
    Send {
        channel: disvoice_protocol::ChannelId,
        reply_to: Option<disvoice_protocol::MessageId>,
    },
    /// `import_gif` of file `index` of an import (F251).
    Import {
        batch: crate::app::model::transfers::outbox::SendId,
        index: usize,
    },
    /// `rename_gif`: accepted, the list is asked again.
    Rename,
    /// `remove_gif`: accepted, the list is asked again.
    Remove,
    /// `set_gif_library` (F252).
    SetLibrary,
}

/// Where the GIFs are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Owner {
    /// "GIF" tab of the composer's picker (F250).
    Picker,
    /// "GIF" tab of the admin menu (F251).
    Admin,
}

/// What the list asks the server for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Lookup {
    /// The most sent (empty search).
    MostSent,
    /// The GIFs whose name matches, by the rule of the search (F221).
    Search(SearchQuery),
    /// No word of at least two characters: nothing is asked (F221).
    TooShort,
}

/// Where the last asked page stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fetch {
    /// On its way, or waiting for the request before it.
    Waiting,
    /// Arrived.
    Settled,
    /// Refused or lost: "Retry" asks it again.
    Failed(RequestError),
}

/// GIFs shown, page after page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Browse {
    pub(crate) server: ServerId,
    pub(crate) owner: Owner,
    /// Text of the search it answers, as typed.
    pub(crate) text: String,
    pub(crate) lookup: Lookup,
    /// Number of this list: a page of another one is never shown.
    pub(crate) list: u64,
    pub(crate) items: Vec<GifItem>,
    /// Cursor of the next page, returned as is.
    pub(crate) next: Option<GifCursor>,
    pub(crate) fetch: Fetch,
}

/// The GIF library, as the client follows it.
#[derive(Debug, Clone, Default)]
pub(crate) struct GifsState {
    pub(crate) browse: Option<Browse>,
    pub(crate) fetcher: Fetcher,
    pub(crate) pictures: GifPictures,
    pub(crate) imports: Imports,
    /// GIFs the shown list drew last (its visible rows).
    near: Vec<disvoice_protocol::GifId>,
    /// A `send_gif` waits for the server: a second click sends nothing.
    sending: bool,
    /// Number of the last list.
    lists: u64,
    /// Last failure of a send, rename, remove or setting, said where the
    /// GIFs are shown.
    pub(crate) error: Option<crate::i18n::Translated>,
}

impl GifsState {
    /// Is the "GIF" tab of the picker showing its list?
    pub(crate) fn picker_shown(&self) -> bool {
        self.browse
            .as_ref()
            .is_some_and(|browse| browse.owner == Owner::Picker)
    }
}

/// May I see the "GIF" tab of this channel's picker? The library is
/// enabled and the channel lets me send files (F236, F252). The server
/// judges again on every send.
pub(crate) fn tab_allowed(state: &ServerState, channel: disvoice_protocol::ChannelId) -> bool {
    state.gif_library() == GifLibraryState::Enabled
        && state
            .channel_files(channel)
            .is_some_and(|policy| may_attach(policy, state.role()))
}

impl AppModel {
    /// Action on the GIF library.
    pub(super) fn gifs_intent(
        &mut self,
        intent: GifIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if !matches!(intent, GifIntent::Near(_)) {
            self.files.gifs.error = None;
        }
        match intent {
            GifIntent::ShowTab => self.show_gif_tab(states),
            GifIntent::More => self.more_gifs(),
            GifIntent::Retry => self.retry_gifs(),
            GifIntent::Send(gif) => self.send_gif(gif, states),
            GifIntent::Near(near) => {
                self.files.gifs.near = near;
                Vec::new()
            }
            GifIntent::Hover(gif) => self.hover_gif(Some(gif)),
            GifIntent::Unhover(gif) => self.unhover_gif(&gif),
            GifIntent::Import(paths) => self.import_gifs(paths, states),
            GifIntent::StartRename(gif) => self.start_gif_rename(gif),
            GifIntent::ConfirmRename => self.confirm_gif_rename(),
            GifIntent::CancelRename => {
                self.cancel_gif_rename();
                Vec::new()
            }
            GifIntent::Remove(gif) => self.remove_gif(gif),
            GifIntent::SetLibrary(state) => self.set_gif_library(state, states),
            GifIntent::ClearImports => {
                self.files.gifs.imports.clear_finished();
                Vec::new()
            }
        }
    }

    /// "GIF" tab of the picker opened on the draft, where it is allowed.
    fn show_gif_tab(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(picker) = self.reacting.picker.as_mut() else {
            return Vec::new();
        };
        let (server, channel) = picker.place;
        let allowed = states
            .state(server)
            .is_some_and(|state| tab_allowed(state, channel));
        if picker.target != PickerTarget::Draft || !allowed {
            return Vec::new();
        }
        picker.show_gifs(&mut self.revisions);
        self.settle_gifs(states)
    }

    /// Where the GIFs should be shown now, and the search typed there.
    fn gifs_wanted(&self, states: &dyn ServerStates) -> Option<(ServerId, Owner, String)> {
        if let Some(Panel::Admin(panel)) = self.panel.as_ref() {
            let admin = states
                .state(panel.server)
                .is_some_and(|state| state.role() == Role::Admin);
            let enabled = states
                .state(panel.server)
                .is_some_and(|state| state.gif_library() == GifLibraryState::Enabled);
            let online = self.slot(panel.server).is_some_and(super::Slot::is_online);
            return (panel.tab == AdminTab::Gifs && admin && enabled && online)
                .then(|| (panel.server, Owner::Admin, String::new()));
        }
        let picker = self.reacting.picker.as_ref().filter(|open| open.gifs())?;
        let (server, channel) = picker.place;
        let state = states.state(server)?;
        let online = self.slot(server).is_some_and(super::Slot::is_online);
        (online && tab_allowed(state, channel) && self.current() == Some(picker.place))
            .then(|| (server, Owner::Picker, picker.search().text().to_owned()))
    }

    /// After each action and event: the list follows what is shown. A
    /// list no longer shown is dropped with its pictures; a new search,
    /// which keeps the thumbnails, or another place starts a new list from
    /// its first page. The tab
    /// of a picker that may no longer show it goes back to the emojis.
    pub(super) fn settle_gifs(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let online: Vec<ServerId> = (self.slots.iter())
            .filter(|slot| slot.is_online())
            .map(|slot| slot.id)
            .collect();
        let gifs = &mut self.files.gifs;
        gifs.pictures.sessions(|server| online.contains(&server));
        gifs.fetcher.sessions(|server| online.contains(&server));
        let wanted = self.gifs_wanted(states);
        // Offline, the tab stays and waits; disabled or without the right,
        // it goes.
        if let Some(picker) = self.reacting.picker.as_mut()
            && picker.gifs()
            && !states
                .state(picker.place.0)
                .is_some_and(|state| tab_allowed(state, picker.place.1))
        {
            picker.show_emojis();
        }
        let current = self
            .files
            .gifs
            .browse
            .as_ref()
            .map(|browse| (browse.server, browse.owner, browse.text.clone()));
        if current == wanted {
            let gifs = &mut self.files.gifs;
            let mut commands = gifs.pictures.settle(gifs.browse.as_ref(), &gifs.near);
            if gifs.picker_shown() {
                commands.extend(self.stop_thread_gif());
            }
            return commands;
        }
        let same_tab = (current.as_ref())
            .zip(wanted.as_ref())
            .is_some_and(|(from, to)| (from.0, from.1) == (to.0, to.1));
        let mut commands = self.leave_list(same_tab);
        if let Some((server, owner, text)) = wanted {
            commands.extend(self.start_list(server, owner, text));
        }
        commands
    }

    /// The list shown is no longer the one wanted; its thumbnails stay for
    /// another search in the same tab.
    fn leave_list(&mut self, same_tab: bool) -> Vec<Command> {
        let gifs = &mut self.files.gifs;
        gifs.browse = None;
        gifs.near.clear();
        gifs.error = None;
        if same_tab {
            gifs.pictures.list_changed()
        } else {
            gifs.pictures.release()
        }
    }

    /// A new list, from its first page.
    fn start_list(&mut self, server: ServerId, owner: Owner, text: String) -> Vec<Command> {
        let gifs = &mut self.files.gifs;
        gifs.lists += 1;
        gifs.near.clear();
        let lookup = lookup(&text);
        let asks = lookup != Lookup::TooShort;
        gifs.browse = Some(Browse {
            server,
            owner,
            text,
            lookup,
            list: gifs.lists,
            items: Vec::new(),
            next: None,
            fetch: if asks { Fetch::Waiting } else { Fetch::Settled },
        });
        if asks {
            self.request_gifs(None)
        } else {
            Vec::new()
        }
    }

    /// "See more": the page after the last one, once it arrived.
    fn more_gifs(&mut self) -> Vec<Command> {
        let next = self
            .files
            .gifs
            .browse
            .as_ref()
            .filter(|browse| browse.fetch == Fetch::Settled)
            .and_then(|browse| browse.next.clone());
        match next {
            Some(cursor) => self.request_gifs(Some(cursor)),
            None => Vec::new(),
        }
    }

    /// "Retry": the refused or lost page is asked again; a cursor the
    /// server no longer reads (`malformed_message`) restarts the list from
    /// its first page.
    fn retry_gifs(&mut self) -> Vec<Command> {
        let Some(browse) = self.files.gifs.browse.as_ref() else {
            return Vec::new();
        };
        let stale = match &browse.fetch {
            Fetch::Failed(RequestError::Rejected(ErrorCode::MalformedMessage)) => true,
            Fetch::Failed(_) => false,
            Fetch::Waiting | Fetch::Settled => return Vec::new(),
        };
        if stale {
            let (server, owner, text) = (browse.server, browse.owner, browse.text.clone());
            let mut commands = self.files.gifs.pictures.release();
            commands.extend(self.start_list(server, owner, text));
            return commands;
        }
        let cursor = browse.next.clone();
        self.request_gifs(cursor)
    }

    /// The list of the admin menu restarts (a GIF imported, renamed or
    /// removed: nothing is broadcast when the library changes).
    pub(super) fn reload_admin_gifs(&mut self) -> Vec<Command> {
        let shown = self
            .files
            .gifs
            .browse
            .as_ref()
            .filter(|browse| browse.owner == Owner::Admin)
            .map(|browse| (browse.server, browse.text.clone()));
        let Some((server, text)) = shown else {
            return Vec::new();
        };
        let mut commands = self.files.gifs.pictures.release();
        commands.extend(self.start_list(server, Owner::Admin, text));
        commands
    }
}

/// What a typed search asks: the most sent when empty, nothing without a
/// word of at least two characters (F221).
pub(crate) fn lookup(text: &str) -> Lookup {
    if text.trim().is_empty() {
        return Lookup::MostSent;
    }
    if Query::new(text).is_empty() {
        return Lookup::TooShort;
    }
    match SearchQuery::new(text.trim()) {
        Ok(query) => Lookup::Search(query),
        Err(_) => Lookup::TooShort,
    }
}

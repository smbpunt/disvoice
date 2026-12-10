//! Search (F220 to F224), model side: top row bar
//! (text and scope), results open in the right column, pages
//! requested one by one. What is readable is decided by the server: the
//! list only shows what it returns, and only removes what it announces
//! deleted, edited, or become unreadable (jump refused, layout
//! changed: the search is then relaunched).

mod events;
mod excerpts;
mod requests;

use disvoice_protocol::{ChannelId, HistoryMode, MessageId, SearchQuery, SearchScope};
use disvoice_text::Query;

use super::super::command::Command;
use super::super::field_text::FieldText;
use super::super::intent::{SearchIntent, SearchScopeChoice};
use super::super::states::ServerStates;
use super::AppModel;
use super::side::Side;
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;
use crate::state::search::{SearchList, SearchRequest, SearchRequests};
use excerpts::SearchExcerpts;

/// Search bar and requests on their way, apart from the open results.
#[derive(Debug, Clone, Default)]
pub(crate) struct SearchMemory {
    /// Bar text (F220).
    pub(crate) bar: FieldText,
    /// Server shown when the bar was last followed: the bar is emptied
    /// when another one is shown.
    bar_server: Option<ServerId>,
    /// Scope chosen for the next search; "This channel" by
    /// default (F220).
    pub(crate) scope: SearchScopeChoice,
    /// Request on its way and request waiting its turn.
    requests: SearchRequests,
    /// Number of the last search launched.
    searches: u64,
    /// Number of the last page request.
    tickets: u64,
    /// Closings of the search: each gives the focus back to the
    /// composer.
    closes: u64,
}

impl SearchMemory {
    /// Number of closings of the search, focus number of the
    /// composer.
    pub(crate) fn closes(&self) -> u64 {
        self.closes
    }
}

/// Search open in the right column (F222).
#[derive(Debug, Clone)]
pub(crate) struct SearchPanel {
    server: ServerId,
    pub(crate) lookup: Lookup,
}

impl SearchPanel {
    /// Server where the search was launched.
    pub(crate) fn server(&self) -> ServerId {
        self.server
    }
}

/// What the open search gave.
#[derive(Debug, Clone)]
pub(crate) enum Lookup {
    /// No word of at least two characters: nothing is sent (F221).
    TooShort,
    /// Search sent, and its results.
    Sent(Box<Running>),
}

impl Lookup {
    /// Search sent, if there is one.
    fn sent(&self) -> Option<&Running> {
        match self {
            Self::Sent(running) => Some(running),
            Self::TooShort => None,
        }
    }

    /// Search sent, to modify.
    fn sent_mut(&mut self) -> Option<&mut Running> {
        match self {
            Self::Sent(running) => Some(running),
            Self::TooShort => None,
        }
    }
}

/// Search sent to the server and its results.
#[derive(Debug, Clone)]
pub(crate) struct Running {
    scope: SearchScope,
    query: SearchQuery,
    /// Searched words, to follow an edited result (F224) and highlight
    /// the found words (F222) by the rule of `crates/text`.
    pub(crate) words: Query,
    /// Number of the search: a page of an older search
    /// is not shown.
    search: u64,
    pub(crate) list: SearchList,
    pub(crate) fetch: Fetch,
    /// Channels of the server and their history setting at the last
    /// request: if they change, what the reader can read may have changed.
    layout: Vec<(ChannelId, HistoryMode)>,
    pub(crate) excerpts: SearchExcerpts,
}

impl Running {
    /// Does this page request serve this search?
    fn serves(&self, request: &SearchRequest) -> bool {
        self.search == request.search
    }
}

/// Where the last requested page stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fetch {
    /// Requested, on its way or waiting its turn.
    Waiting,
    /// Arrived.
    Settled,
    /// Refused or lost: "Retry" requests it again.
    Failed(RequestError),
}

impl AppModel {
    /// Action on the search (F220, F222).
    pub(super) fn search_intent(
        &mut self,
        action: SearchIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            SearchIntent::Scope(choice) => self.change_scope(choice, states),
            SearchIntent::Launch => {
                let text = self.side.search.bar.text().to_owned();
                self.launch_search(&text, states)
            }
            SearchIntent::More => self.more_results(),
            SearchIntent::Retry => self.retry_search(),
            // Esc in the bar first closes the emoji picker
            // open over it (F206), as everywhere else.
            SearchIntent::Close if self.reacting.close_picker() => Vec::new(),
            SearchIntent::Close => {
                self.close_search();
                Vec::new()
            }
        }
    }

    /// Choice of scope at the top of the results (F220): the search shown
    /// is relaunched at once with the new scope, from its first page; a
    /// page still on its way will be ignored. Without a sent search
    /// shown, the scope changes for the next one and nothing is sent; with
    /// the same scope, or without a shown channel to relaunch in, nothing
    /// changes: the chip never tells a scope its results do not have.
    fn change_scope(
        &mut self,
        choice: SearchScopeChoice,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if self.side.search.scope == choice {
            return Vec::new();
        }
        let Some(text) = self
            .running()
            .map(|running| running.query.as_str().to_owned())
        else {
            self.side.search.scope = choice;
            return Vec::new();
        };
        if self.current().is_none() {
            return Vec::new();
        }
        self.side.search.scope = choice;
        self.launch_search(&text, states)
    }

    /// Enter in the bar (or a scope change): the search for `text` opens in
    /// the right column, in place of the members or the pins. Empty text:
    /// nothing opens. Without a word of at least two characters, nothing
    /// is sent (F221). « Ce canal » means the shown channel (F222).
    fn launch_search(&mut self, text: &str, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = self.current() else {
            return Vec::new();
        };
        if text.trim().is_empty() {
            return Vec::new();
        }
        let words = Query::new(text);
        let query = SearchQuery::new(text).ok().filter(|_| !words.is_empty());
        self.side.search.requests.drop_queued();
        let Some(query) = query else {
            self.show_side(Side::Search(Box::new(SearchPanel {
                server,
                lookup: Lookup::TooShort,
            })));
            return Vec::new();
        };
        let scope = match self.side.search.scope {
            SearchScopeChoice::Channel => SearchScope::Channel {
                channel_id: channel,
            },
            SearchScopeChoice::Server => SearchScope::Server,
        };
        self.side.search.searches += 1;
        let running = Running {
            scope,
            query,
            words,
            search: self.side.search.searches,
            list: SearchList::default(),
            fetch: Fetch::Waiting,
            layout: states.state(server).map(layout).unwrap_or_default(),
            excerpts: SearchExcerpts::default(),
        };
        self.show_side(Side::Search(Box::new(SearchPanel {
            server,
            lookup: Lookup::Sent(Box::new(running)),
        })));
        self.request_results(None)
    }

    /// "See more results": the results older than the
    /// last one received (F222), once the previous page has arrived.
    fn more_results(&mut self) -> Vec<Command> {
        let next = self
            .running()
            .filter(|running| running.fetch == Fetch::Settled)
            .and_then(|running| running.list.next_page());
        match next {
            Some(oldest) => self.request_results(Some(oldest)),
            None => Vec::new(),
        }
    }

    /// "Retry": the refused or lost page is requested again, the
    /// first one if none has arrived.
    fn retry_search(&mut self) -> Vec<Command> {
        let Some(running) = self.running() else {
            return Vec::new();
        };
        if !matches!(running.fetch, Fetch::Failed(_)) {
            return Vec::new();
        }
        let cursor = if running.list.loaded() {
            running.list.next_page()
        } else {
            None
        };
        self.request_results(cursor)
    }

    /// Closes the search: the column goes back to the members, the bar
    /// empties and goes back to "This channel", the composer takes the focus back.
    /// A page still on its way will be ignored.
    fn close_search(&mut self) {
        if self.side.shown.search().is_some() {
            self.show_side(Side::Members);
        } else {
            self.search_closed();
        }
        self.side.search.closes += 1;
    }

    /// The results are no longer shown (closed, replaced by the
    /// pinned, other server): the bar empties and goes back to "This
    /// channel". A page still on its way will be ignored.
    pub(super) fn search_closed(&mut self) {
        self.side.search.requests.drop_queued();
        self.side.search.bar.write("", &mut self.revisions);
        self.side.search.scope = SearchScopeChoice::default();
    }

    /// The bar follows the shown server: text typed in one server, not
    /// yet searched, is not left in the bar of another (F220). A detour
    /// through a screen without a server (home) keeps it, like the
    /// results.
    pub(super) fn search_bar_follows(&mut self, shown: Option<ServerId>) {
        let memory = &mut self.side.search;
        if shown.is_none() || memory.bar_server == shown {
            return;
        }
        memory.bar_server = shown;
        if !memory.bar.text().is_empty() {
            memory.bar.write("", &mut self.revisions);
        }
    }

    /// Search sent and open.
    pub(super) fn running(&self) -> Option<&Running> {
        self.side.shown.search()?.lookup.sent()
    }

    /// Search sent and open on this server, to modify.
    pub(super) fn running_on(&mut self, server: ServerId) -> Option<&mut Running> {
        let panel = self.side.shown.search_mut()?;
        if panel.server != server {
            return None;
        }
        panel.lookup.sent_mut()
    }

    /// A jump to this message was refused: it is no longer readable, its
    /// result is removed (F224).
    pub(super) fn search_result_gone(&mut self, server: ServerId, message: MessageId) {
        if let Some(running) = self.running_on(server) {
            running.list.removed(message);
        }
    }

    /// Draws the excerpts of the open results, before each published screen
    /// (F193, F222).
    pub(super) fn sync_search_excerpts(&mut self, states: &dyn ServerStates) {
        let Some(server) = self.side.shown.search().map(SearchPanel::server) else {
            return;
        };
        let Some(state) = states.state(server) else {
            return;
        };
        if let Some(running) = self.running_on(server) {
            running
                .excerpts
                .sync(&running.words, running.list.messages(), state);
        }
    }
}

/// Channels of the server and their history setting.
fn layout(state: &ServerState) -> Vec<(ChannelId, HistoryMode)> {
    state
        .channels()
        .iter()
        .map(|channel| (channel.id, channel.history))
        .collect()
}

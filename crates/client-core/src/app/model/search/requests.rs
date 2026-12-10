//! Pages of results requested from the server, one at a time (F222): a
//! `search_results` page does not say which request it answers, so it
//! is attached to the only request on its way. A request made
//! in the meantime waits its turn, and goes out when the previous one has its page,
//! its refusal or its cut. Each request ends that way: never an endless
//! "Searching…".

use disvoice_protocol::{ChatMessage, ClientMessage, HistoryState};

use super::super::super::command::{Command, Purpose};
use super::super::{AppModel, Slot};
use super::Fetch;
use crate::servers::{RequestError, ServerId};
use crate::state::search::{SearchCursor, SearchRequest};

impl AppModel {
    /// Requests a page of the open search: right away if nothing
    /// is on its way, otherwise in its turn. Offline, the search fails
    /// and "Retry" will request it again.
    pub(super) fn request_results(&mut self, cursor: SearchCursor) -> Vec<Command> {
        let Some(server) = self.side.shown.search().map(|panel| panel.server) else {
            return Vec::new();
        };
        let online = self.slot(server).is_some_and(Slot::is_online);
        let ticket = self.side.search.tickets + 1;
        let Some(running) = self.running_on(server) else {
            return Vec::new();
        };
        if !online {
            running.fetch = Fetch::Failed(RequestError::NotConnected);
            return Vec::new();
        }
        running.fetch = Fetch::Waiting;
        let request = SearchRequest {
            server,
            search: running.search,
            ticket,
            cursor,
        };
        self.side.search.tickets = ticket;
        match self.side.search.requests.submit(request) {
            Some(sent) => self.send_or_drop(sent),
            None => Vec::new(),
        }
    }

    /// The request on its way is finished: the one that was waiting goes out, if its
    /// search is still open.
    pub(super) fn next_results(&mut self) -> Vec<Command> {
        while let Some(sent) = self.side.search.requests.next() {
            let commands = self.send_or_drop(sent);
            if !commands.is_empty() {
                return commands;
            }
        }
        Vec::new()
    }

    /// Command of a request that has just gone on its way; if its
    /// search is no longer open, it is forgotten without going out.
    fn send_or_drop(&mut self, request: SearchRequest) -> Vec<Command> {
        let message = self
            .side
            .shown
            .search()
            .filter(|panel| panel.server == request.server)
            .and_then(|panel| panel.lookup.sent())
            .filter(|running| running.serves(&request))
            .map(|running| ClientMessage::SearchMessages {
                scope: running.scope,
                query: running.query.clone(),
                before: request.cursor,
            });
        match message {
            Some(message) => vec![Command::Request {
                server: request.server,
                message,
                purpose: Purpose::Search(request.ticket),
            }],
            None => {
                self.side.search.requests.refused(request.ticket);
                Vec::new()
            }
        }
    }

    /// `search_results` page received: that of the request on its way for this
    /// server, shown if it serves the open search.
    pub(super) fn results_arrived(
        &mut self,
        server: ServerId,
        (messages, older): (&[ChatMessage], HistoryState),
    ) -> Vec<Command> {
        if let Some(request) = self.side.search.requests.answered(server)
            && let Some(running) = self.running_on(server)
            && running.serves(&request)
        {
            running.list.page(request.cursor, messages, older);
            running.fetch = Fetch::Settled;
        }
        self.next_results()
    }

    /// Request refused, or gone without an answer (connection cut): the
    /// open search says why, and "Retry" requests it again. A
    /// refusal of an already forgotten request is ignored.
    pub(in super::super) fn search_refused(
        &mut self,
        ticket: u64,
        error: &RequestError,
    ) -> Vec<Command> {
        let Some(request) = self.side.search.requests.refused(ticket) else {
            return Vec::new();
        };
        if let Some(running) = self.running_on(request.server)
            && running.serves(&request)
        {
            running.fetch = Fetch::Failed(error.clone());
        }
        self.next_results()
    }

    /// Connection lost: its requests will not get a page, the search
    /// open on this server fails if it was awaiting one.
    pub(super) fn results_lost(&mut self, server: ServerId) -> Vec<Command> {
        self.side.search.requests.lost(server);
        if let Some(running) = self.running_on(server)
            && running.fetch == Fetch::Waiting
        {
            running.fetch = Fetch::Failed(RequestError::Interrupted);
        }
        self.next_results()
    }
}

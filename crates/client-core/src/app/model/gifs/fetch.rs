//! Pages of GIFs asked one at a time per server (F250): each `fetch_gifs` goes out
//! with a ticket, and its `gifs` comes back attached to it by its
//! `request_id`, through the connection. A page asked meanwhile waits for
//! the one on its way; the answer of a list no longer shown (another
//! search typed in the meantime) is dropped, then the page the shown list
//! wants goes out.

use std::collections::HashMap;

use disvoice_protocol::{ClientMessage, FetchGifs, FileRequest, GifCursor, GifPage, ServerMessage};

use super::{Fetch, Lookup};
use crate::app::command::{Asked, Command};
use crate::app::model::AppModel;
use crate::servers::{RequestError, ServerId};

/// A request on its way.
#[derive(Debug, Clone, PartialEq, Eq)]
struct InFlight {
    ticket: u64,
    /// List it was asked for.
    list: u64,
}

/// One request at a time per server.
#[derive(Debug, Clone, Default)]
pub(crate) struct Fetcher {
    in_flight: HashMap<ServerId, InFlight>,
    /// The shown list wants a page of its server once the one on its way
    /// there is back.
    wanted: Option<(ServerId, Option<GifCursor>)>,
    tickets: u64,
}

impl Fetcher {
    /// Servers whose session ended: their requests will never be answered
    /// (a late answer is not theirs any more).
    pub(super) fn sessions(&mut self, online: impl Fn(ServerId) -> bool) {
        self.in_flight.retain(|server, _| online(*server));
        self.wanted.take_if(|(server, _)| !online(*server));
    }

    /// Is a request on its way to `server`?
    #[cfg(test)]
    pub(crate) fn busy(&self, server: ServerId) -> bool {
        self.in_flight.contains_key(&server)
    }
}

impl AppModel {
    /// Asks the page after `cursor` (the first for `None`) of the shown
    /// list: now if nothing is on its way, otherwise in its turn.
    pub(super) fn request_gifs(&mut self, cursor: Option<GifCursor>) -> Vec<Command> {
        let gifs = &mut self.files.gifs;
        let Some(browse) = gifs.browse.as_mut() else {
            return Vec::new();
        };
        browse.fetch = Fetch::Waiting;
        if gifs.fetcher.in_flight.contains_key(&browse.server) {
            gifs.fetcher.wanted = Some((browse.server, cursor));
            return Vec::new();
        }
        gifs.fetcher.wanted = None;
        let query = match &browse.lookup {
            Lookup::MostSent => None,
            Lookup::Search(query) => Some(query.clone()),
            Lookup::TooShort => {
                browse.fetch = Fetch::Settled;
                return Vec::new();
            }
        };
        let fetcher = &mut gifs.fetcher;
        fetcher.tickets += 1;
        let ticket = fetcher.tickets;
        let sent = InFlight {
            ticket,
            list: browse.list,
        };
        fetcher.in_flight.insert(browse.server, sent);
        let message = ClientMessage::Files(FileRequest::FetchGifs(FetchGifs { query, cursor }));
        vec![Command::Ask {
            server: browse.server,
            message,
            asked: Asked::Gifs(ticket),
        }]
    }

    /// Answer to the request of `ticket`: its page, or why there is none.
    /// Shown only if its list still is; then the page waiting goes out.
    pub(crate) fn gifs_answered(
        &mut self,
        server: ServerId,
        ticket: u64,
        answer: Result<ServerMessage, RequestError>,
    ) -> Vec<Command> {
        let gifs = &mut self.files.gifs;
        let fetcher = &mut gifs.fetcher;
        if fetcher.in_flight.get(&server).map(|sent| sent.ticket) != Some(ticket) {
            return Vec::new();
        }
        let Some(sent) = fetcher.in_flight.remove(&server) else {
            return Vec::new();
        };
        let wanted = fetcher
            .wanted
            .take_if(|(at, _)| *at == server)
            .map(|(_, cursor)| cursor);
        if let Some(browse) = gifs
            .browse
            .as_mut()
            .filter(|browse| browse.list == sent.list)
            && wanted.is_none()
        {
            match page(answer) {
                Ok(page) => {
                    browse.items.extend(page.items);
                    browse.next = page.next;
                    browse.fetch = Fetch::Settled;
                }
                Err(error) => browse.fetch = Fetch::Failed(error),
            }
        }
        let mut commands = match wanted {
            Some(cursor) => self.request_gifs(cursor),
            None => Vec::new(),
        };
        // The thumbnails of the page arrived are asked in the same turn.
        let gifs = &mut self.files.gifs;
        commands.extend(gifs.pictures.settle(gifs.browse.as_ref(), &gifs.near));
        commands
    }
}

/// The page of an answer; any other message is not one.
fn page(answer: Result<ServerMessage, RequestError>) -> Result<GifPage, RequestError> {
    match answer? {
        ServerMessage::Gifs(page) => Ok(page),
        other => {
            tracing::warn!("fetch_gifs answered by {other:?}");
            Err(RequestError::Interrupted)
        }
    }
}

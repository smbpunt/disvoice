//! Search results (F222, F224) and requests in progress, as pure
//! logic.
//!
//! The results contain only what the server returned: it never returns
//! a message the requester cannot read (F223). The client
//! removes from it only what the server tells it to remove (deleted message,
//! edited so that it no longer matches).
//!
//! A `search_results` page does not say which request it answers. The
//! client therefore never has more than one request in flight: a new
//! search started while a page is awaited waits its turn
//! ([`SearchRequests`]), and the late page, attached to the request
//! it serves, is not shown. A page, a refusal or a cut
//! ends the request in flight: nothing stays "searching" forever.

use std::collections::BTreeMap;

use disvoice_protocol::{ChatMessage, HistoryState, MessageContent, MessageId};
use disvoice_text::Query;

use crate::servers::ServerId;

/// Results received from a search, from newest to oldest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchList {
    /// Results, by identifier.
    messages: BTreeMap<MessageId, ChatMessage>,
    /// Oldest result received, even if removed since: bound of the next
    /// page (`before`).
    oldest: Option<MessageId>,
    /// The first page has arrived.
    loaded: bool,
    /// Are there results older than `oldest`?
    older: HistoryState,
}

impl Default for SearchList {
    /// Empty list, waiting for its first page.
    fn default() -> Self {
        Self {
            messages: BTreeMap::new(),
            oldest: None,
            loaded: false,
            older: HistoryState::Complete,
        }
    }
}

/// Page requested: `None` for the newest, otherwise the results older
/// than this message.
pub(crate) type SearchCursor = Option<MessageId>;

impl SearchList {
    /// Results, from newest to oldest (F222).
    pub(crate) fn messages(&self) -> impl Iterator<Item = &ChatMessage> {
        self.messages.values().rev()
    }

    /// Has the first page arrived?
    pub(crate) fn loaded(&self) -> bool {
        self.loaded
    }

    /// Bound of the next page, if older results remain:
    /// the oldest result received ("See more results").
    pub(crate) fn next_page(&self) -> Option<MessageId> {
        let oldest = self.oldest?;
        (self.loaded && self.older == HistoryState::More).then_some(oldest)
    }

    /// Page received in response to request `cursor`: the first replaces
    /// the list; a later one adds only the results older
    /// than its cursor, without duplicates.
    pub(crate) fn page(
        &mut self,
        cursor: SearchCursor,
        messages: &[ChatMessage],
        older: HistoryState,
    ) {
        match cursor {
            None => *self = Self::default(),
            Some(_) if !self.loaded => return,
            Some(_) => {}
        }
        self.loaded = true;
        let kept = messages
            .iter()
            .filter(|message| cursor.is_none_or(|before| message.id < before));
        for message in kept {
            self.oldest = Some(
                self.oldest
                    .map_or(message.id, |oldest| oldest.min(message.id)),
            );
            self.messages.insert(message.id, message.clone());
        }
        self.older = older;
    }

    /// Deleted message: it disappears from the results (F224).
    pub(crate) fn removed(&mut self, id: MessageId) {
        self.messages.remove(&id);
    }

    /// Edited message: a displayed result shows the new text if it
    /// still matches the search, and disappears otherwise (F224). The
    /// rule is that of `crates/text` ([`Query::matches`]), the same as
    /// the server's.
    pub(crate) fn edited(&mut self, message: &ChatMessage, query: &Query) {
        if !self.messages.contains_key(&message.id) {
            return;
        }
        if query.matches(&searchable_text(&message.content)) {
            self.messages.insert(message.id, message.clone());
        } else {
            self.removed(message.id);
        }
    }
}

/// Text of a message as the search sees it (F245), as the server
/// builds it: its text followed by the names of its files, or the title of
/// the note of a playback (F540).
fn searchable_text(content: &MessageContent) -> String {
    let content = match content {
        MessageContent::Text(content) => content,
        MessageContent::Playback(note) => {
            let title = note.title().map(disvoice_protocol::PreviewTitle::as_str);
            return title.unwrap_or_default().to_owned();
        }
        MessageContent::Unknown => return String::new(),
    };
    let names = content.attachments().iter().map(|file| file.name.as_str());
    let body = content.body().map(disvoice_protocol::MessageBody::as_str);
    body.into_iter().chain(names).collect::<Vec<_>>().join(" ")
}

/// A page request: the search it serves, its number and its
/// cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SearchRequest {
    /// Connection that carries it.
    pub(crate) server: ServerId,
    /// Search served: a new search makes the pages
    /// of the previous ones obsolete.
    pub(crate) search: u64,
    /// Request number, specific to each: a refusal names its request.
    pub(crate) ticket: u64,
    /// Page requested.
    pub(crate) cursor: SearchCursor,
}

/// Request in flight and request waiting its turn.
///
/// A single request is in flight: the page that arrives is its own. A
/// request made meanwhile waits until the first has its page, its refusal
/// or its cut; a more recent one replaces it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SearchRequests {
    sent: Option<SearchRequest>,
    queued: Option<SearchRequest>,
}

impl SearchRequests {
    /// A request is ready: sent right away if nothing is in
    /// flight (returned to be sent), otherwise kept for later, in place
    /// of the one that was waiting.
    pub(crate) fn submit(&mut self, request: SearchRequest) -> Option<SearchRequest> {
        if self.sent.is_some() {
            self.queued = Some(request);
            return None;
        }
        self.sent = Some(request);
        Some(request)
    }

    /// Page received from `server`: the request in flight that it ends, if
    /// it came from that connection.
    pub(crate) fn answered(&mut self, server: ServerId) -> Option<SearchRequest> {
        self.sent.take_if(|request| request.server == server)
    }

    /// Refusal of request `ticket`: the request in flight that it ends,
    /// if it names it. A refusal of an already forgotten request (cut) is
    /// ignored.
    pub(crate) fn refused(&mut self, ticket: u64) -> Option<SearchRequest> {
        self.sent.take_if(|request| request.ticket == ticket)
    }

    /// Connection lost: its requests, in flight or waiting, will have
    /// no page. Returns the one that was in flight.
    pub(crate) fn lost(&mut self, server: ServerId) -> Option<SearchRequest> {
        self.queued.take_if(|request| request.server == server);
        self.sent.take_if(|request| request.server == server)
    }

    /// The search is closed: the waiting request no longer goes out.
    /// The one in flight will have its page, ignored.
    pub(crate) fn drop_queued(&mut self) {
        self.queued = None;
    }

    /// Nothing in flight any more: the waiting request goes out (returned to be
    /// sent).
    pub(crate) fn next(&mut self) -> Option<SearchRequest> {
        if self.sent.is_some() {
            return None;
        }
        self.sent = self.queued.take();
        self.sent
    }
}

#[cfg(test)]
mod tests;

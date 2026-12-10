//! List of a channel's pinned messages (F218) and pages requested from the
//! server, as pure logic.
//!
//! The list contains only what the server returned or announced: `pins`
//! carries only the pinned messages readable by the requester, and
//! `message_pinned` is sent only to those who read the message (F55). The
//! client removes nothing from it on its own.
//!
//! A `pins` page does not say which request it answers. The server
//! answers in the order of the requests of one connection: [`PinRequests`]
//! keeps the requests in progress, in that order, to attach each
//! page to its own, even when the list was closed or reopened between
//! the two, and even when a refusal arrives after the next page.

use std::collections::{BTreeMap, VecDeque};

use disvoice_protocol::{ChannelId, ChatMessage, HistoryState, MessageId, PinState};

/// Pinned page requested: `None` for the most recent, otherwise those
/// before this message.
pub(crate) type PinCursor = Option<MessageId>;

/// Pinned messages of a channel, as the client knows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PinList {
    /// Loaded pinned messages, by identifier.
    messages: BTreeMap<MessageId, ChatMessage>,
    /// The first page has arrived.
    loaded: bool,
    /// Are there pinned messages older than the oldest loaded one?
    older: HistoryState,
}

impl Default for PinList {
    /// Empty list, waiting for its first page.
    fn default() -> Self {
        Self {
            messages: BTreeMap::new(),
            loaded: false,
            older: HistoryState::Complete,
        }
    }
}

/// What an announced pin asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pinned {
    /// Nothing: the list already shows it, or an upcoming page will contain it.
    Nothing,
    /// The message is not known: the list must be requested again.
    Reload,
}

impl PinList {
    /// Loaded pinned messages, from newest to oldest (F218).
    pub(crate) fn messages(&self) -> impl Iterator<Item = &ChatMessage> {
        self.messages.values().rev()
    }

    /// Has the first page arrived?
    pub(crate) fn loaded(&self) -> bool {
        self.loaded
    }

    /// All the loaded ones are gone while older ones remain:
    /// with no older loaded one as a cursor, the list must be requested again.
    pub(crate) fn exhausted(&self) -> bool {
        self.loaded && self.messages.is_empty() && self.older == HistoryState::More
    }

    /// Next page to request, if older pinned messages remain.
    pub(crate) fn next_page(&self) -> Option<MessageId> {
        let oldest = self.messages.keys().next().copied()?;
        (self.loaded && self.older == HistoryState::More).then_some(oldest)
    }

    /// Page received in response to request `cursor`: the first replaces
    /// the list, a later one adds the pinned messages older than its
    /// cursor.
    pub(crate) fn page(
        &mut self,
        cursor: PinCursor,
        messages: &[ChatMessage],
        older: HistoryState,
    ) {
        match cursor {
            None => {
                self.messages.clear();
                self.loaded = true;
            }
            Some(_) if !self.loaded => return,
            Some(_) => {}
        }
        let kept = messages
            .iter()
            .filter(|message| cursor.is_none_or(|before| message.id < before));
        for message in kept {
            self.messages.insert(message.id, message.clone());
        }
        self.older = older;
    }

    /// A message has just been pinned: `known` is its content, if it is
    /// loaded in the thread. Older than the loaded pinned messages when any
    /// remain, an upcoming page will contain it; before the first page,
    /// it is up to the model to request it again.
    pub(crate) fn pinned(&mut self, id: MessageId, known: Option<&ChatMessage>) -> Pinned {
        let later_page = self.older == HistoryState::More
            && self
                .messages
                .keys()
                .next()
                .is_some_and(|oldest| id < *oldest);
        if !self.loaded || later_page || self.messages.contains_key(&id) {
            return Pinned::Nothing;
        }
        match known {
            Some(message) => {
                let mut message = message.clone();
                message.pin = PinState::Pinned;
                self.messages.insert(id, message);
                Pinned::Nothing
            }
            None => Pinned::Reload,
        }
    }

    /// Message unpinned or deleted: removed (F219).
    pub(crate) fn removed(&mut self, id: MessageId) {
        self.messages.remove(&id);
    }

    /// Edited message: its excerpt follows the new text; unpinned
    /// in the meantime, it is removed.
    pub(crate) fn edited(&mut self, message: &ChatMessage) {
        if !self.messages.contains_key(&message.id) {
            return;
        }
        match message.pin {
            PinState::Pinned => {
                self.messages.insert(message.id, message.clone());
            }
            PinState::Unpinned => self.removed(message.id),
        }
    }
}

/// Pinned request sent and not yet answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sent {
    channel: ChannelId,
    cursor: PinCursor,
    /// A first page was requested again since: the answer to this one
    /// is no longer to be shown.
    stale: bool,
}

/// What a received page is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PinAnswer {
    /// Response to request `cursor`.
    Page(PinCursor),
    /// Response to a request superseded by a re-request: ignored.
    Stale,
    /// No request was waiting for this page: ignored.
    Unexpected,
}

/// What a refusal says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PinRefusal {
    /// The refused request was still waiting for its page.
    Known,
    /// A page was attached to it wrongly, before the refusal arrived:
    /// the list must be requested again.
    Misread,
}

/// Pinned requests sent on a connection and not yet
/// answered, in order of sending.
///
/// The server answers in order, but a refusal arrives by another
/// path than the pages, sometimes after the page of the next request.
/// A page that cannot answer the oldest request of its
/// channel (a pinned message at least as recent as its cursor) makes it be held
/// as refused; a refusal that no longer finds its request signals a page
/// wrongly attached. Nothing stays pending: each request has its page or
/// its refusal, and a cut empties everything.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PinRequests {
    queue: VecDeque<Sent>,
    /// Requests held as refused before their refusal arrives.
    skipped: Vec<(ChannelId, PinCursor)>,
}

impl PinRequests {
    /// Request sent. A first page makes the previous requests
    /// of the same channel obsolete.
    pub(crate) fn sent(&mut self, channel: ChannelId, cursor: PinCursor) {
        if cursor.is_none() {
            for sent in self.queue.iter_mut().filter(|sent| sent.channel == channel) {
                sent.stale = true;
            }
        }
        self.queue.push_back(Sent {
            channel,
            cursor,
            stale: false,
        });
    }

    /// Page received for `channel`, whose most recent pinned message is
    /// `newest`. The older requests of other channels were
    /// refused: they are forgotten.
    pub(crate) fn answered(&mut self, channel: ChannelId, newest: Option<MessageId>) -> PinAnswer {
        while let Some(index) = self.queue.iter().position(|sent| sent.channel == channel) {
            let Some(sent) = self.queue.drain(..=index).next_back() else {
                break;
            };
            let impossible = sent
                .cursor
                .is_some_and(|before| newest.is_some_and(|newest| newest >= before));
            if impossible {
                self.skipped.push((channel, sent.cursor));
            } else if sent.stale {
                return PinAnswer::Stale;
            } else {
                return PinAnswer::Page(sent.cursor);
            }
        }
        PinAnswer::Unexpected
    }

    /// Request refused by the server: it will have no page.
    pub(crate) fn refused(&mut self, channel: ChannelId, cursor: PinCursor) -> PinRefusal {
        let key = (channel, cursor);
        if let Some(index) = self.skipped.iter().position(|skipped| *skipped == key) {
            self.skipped.remove(index);
            return PinRefusal::Known;
        }
        let found = self
            .queue
            .iter()
            .position(|sent| (sent.channel, sent.cursor) == key);
        if let Some(index) = found {
            self.queue.remove(index);
            return PinRefusal::Known;
        }
        // Its page was taken by a later request, whose answer,
        // already attached, will no longer come.
        if let Some(index) = self.queue.iter().position(|sent| sent.channel == channel) {
            self.queue.remove(index);
        }
        PinRefusal::Misread
    }

    /// Is a page expected for this channel?
    pub(crate) fn waiting(&self, channel: ChannelId) -> bool {
        self.queue.iter().any(|sent| sent.channel == channel)
    }
}

#[cfg(test)]
mod tests;

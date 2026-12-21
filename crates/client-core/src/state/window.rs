//! Loaded message window of a channel (F32, F214), as pure logic:
//! a single one per channel, at the latest messages or detached around an
//! old message.
//!
//! A history page does not say which request it answers: the
//! window keeps the single page it awaits (the last requested) and
//! accepts only a page that matches it. A late page (request
//! replaced by a jump or a return to the latest messages) is ignored,
//! unless it alone forms a valid window for the awaited page
//! (it contains the target message, or goes up to the last message
//! of the channel): each page is a continuous run of messages, with its
//! two edges. The window never keeps two pieces separated by a
//! gap.

use std::collections::{BTreeMap, BTreeSet};
#[cfg(any(feature = "share", test))]
use std::ops::Bound;

use disvoice_protocol::{
    ChatMessage, HistoryAnchor, HistoryState, LinkPreview, MessageId, PinState,
};

/// Where the window stands in the channel history.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WindowPlace {
    /// It contains the latest messages: a received message is added to it.
    #[default]
    Latest,
    /// More recent messages exist outside it: a received message
    /// does not enter it (it would leave a gap), it counts only as
    /// unread.
    Detached,
}

/// History page received: at most 50 messages, from newest to
/// oldest, and what remains on each side.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Page<'a> {
    pub(crate) messages: &'a [ChatMessage],
    pub(crate) older: HistoryState,
    pub(crate) newer: HistoryState,
}

/// Loaded messages of a channel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MessageWindow {
    /// Loaded messages, by increasing identifier, without gaps.
    messages: BTreeMap<MessageId, ChatMessage>,
    /// The start of the channel has been reached.
    start_reached: bool,
    place: WindowPlace,
    /// Page requested and not yet received.
    awaited: Option<HistoryAnchor>,
    /// Messages received live while the window was detached, hence
    /// outside it: a page that says "nothing after" but ends before
    /// them does not reach the latest messages (it was read before
    /// their arrival).
    beyond: BTreeSet<MessageId>,
    /// The window has received at least one page: without it, the messages received
    /// live are only the end of the channel, not its history.
    paged: bool,
}

impl MessageWindow {
    /// Loaded messages, from oldest to newest.
    pub(crate) fn messages(&self) -> impl Iterator<Item = &ChatMessage> {
        self.messages.values()
    }

    /// Loaded message.
    pub(crate) fn get(&self, id: MessageId) -> Option<&ChatMessage> {
        self.messages.get(&id)
    }

    /// The rows `drawn` (sorted), the latest first, then `margin` rows
    /// after them and `margin` before; without rows drawn, the `opening`
    /// latest. Reads only those, whatever the number loaded.
    #[cfg(feature = "share")]
    pub(crate) fn near(
        &self,
        drawn: &[MessageId],
        (margin, opening): (usize, usize),
    ) -> Vec<&ChatMessage> {
        let (Some(first), Some(last)) = (drawn.first(), drawn.last()) else {
            return self.messages.values().rev().take(opening).collect();
        };
        let mut near: Vec<&ChatMessage> = drawn
            .iter()
            .rev()
            .filter_map(|id| self.messages.get(id))
            .collect();
        let after = self
            .messages
            .range((Bound::Excluded(*last), Bound::Unbounded))
            .take(margin);
        let before = self.messages.range(..*first).rev().take(margin);
        near.extend(after.chain(before).map(|(_, message)| message));
        near
    }

    /// Oldest loaded message.
    pub(crate) fn oldest(&self) -> Option<MessageId> {
        self.messages.keys().next().copied()
    }

    /// Newest loaded message.
    pub(crate) fn newest(&self) -> Option<MessageId> {
        self.messages.keys().next_back().copied()
    }

    /// Newest message of the channel, when the window holds the latest
    /// messages; `None` when detached or empty.
    pub(crate) fn latest(&self) -> Option<&ChatMessage> {
        (self.place == WindowPlace::Latest)
            .then(|| self.messages.values().next_back())
            .flatten()
    }

    /// Is the whole channel loaded, from its start to its latest message?
    pub(crate) fn whole(&self) -> bool {
        self.start_reached && self.place == WindowPlace::Latest
    }

    /// Is the start of the channel loaded?
    pub(crate) fn start_reached(&self) -> bool {
        self.start_reached
    }

    /// At the latest messages or detached.
    #[cfg(any(feature = "share", test))]
    pub(crate) fn place(&self) -> WindowPlace {
        self.place
    }

    /// Page requested and not yet received.
    #[cfg(feature = "share")]
    pub(crate) fn awaited(&self) -> Option<HistoryAnchor> {
        self.awaited
    }

    /// Has it received at least one page?
    #[cfg(any(feature = "share", test))]
    pub(crate) fn paged(&self) -> bool {
        self.paged
    }

    /// First message loaded after `id`.
    #[cfg(any(feature = "share", test))]
    pub(crate) fn first_after(&self, id: MessageId) -> Option<MessageId> {
        self.messages
            .range((Bound::Excluded(id), Bound::Unbounded))
            .next()
            .map(|(id, _)| *id)
    }

    /// A page is requested: it is now the only one awaited. The
    /// window changes only on its arrival (a return to the latest messages
    /// that fails leaves it as it is).
    pub(crate) fn requested(&mut self, anchor: HistoryAnchor) {
        self.awaited = Some(anchor);
    }

    /// Page received: taken if it answers the awaited page, otherwise ignored.
    /// Returns `true` if it is taken.
    pub(crate) fn received(&mut self, page: Page<'_>) -> bool {
        let Some(anchor) = self.awaited else {
            return false;
        };
        if !self.fits(anchor, &page) {
            return false;
        }
        self.awaited = None;
        self.paged = true;
        match anchor {
            HistoryAnchor::Latest if self.place == WindowPlace::Latest => self.join(&page),
            HistoryAnchor::Latest | HistoryAnchor::Around { .. } => self.replace(&page),
            HistoryAnchor::Before { .. } => {
                self.insert(page.messages);
                self.start_reached = page.older == HistoryState::Complete;
            }
            HistoryAnchor::After { .. } => {
                self.insert(page.messages);
                self.settle(page.newer);
            }
        }
        true
    }

    /// Window position after a page that says what remains after
    /// it: "nothing more" holds only if no message received outside the
    /// window is more recent than its end.
    fn settle(&mut self, newer: HistoryState) {
        let missed = self
            .beyond
            .last()
            .is_some_and(|last| self.newest().is_none_or(|newest| *last > newest));
        self.place = match newer {
            HistoryState::Complete if !missed => {
                self.beyond.clear();
                WindowPlace::Latest
            }
            HistoryState::Complete | HistoryState::More => WindowPlace::Detached,
        };
    }

    /// Does the page answer `anchor`? `before` and `after` are only
    /// bounds: their message may have been deleted since the request, the page
    /// then touches the new edge of the window.
    fn fits(&self, anchor: HistoryAnchor, page: &Page<'_>) -> bool {
        let mut ids = page.messages.iter().map(|message| message.id);
        match anchor {
            HistoryAnchor::Latest => page.newer == HistoryState::Complete,
            HistoryAnchor::Around { message_id } => ids.any(|id| id == message_id),
            HistoryAnchor::Before { message_id } => {
                self.oldest().is_none_or(|oldest| message_id <= oldest)
                    && ids.all(|id| id < message_id)
            }
            HistoryAnchor::After { message_id } => {
                self.place == WindowPlace::Detached
                    && self.newest().is_none_or(|newest| message_id >= newest)
                    && ids.all(|id| id > message_id)
            }
        }
    }

    /// Window replaced by the page, placed according to its edges. A
    /// window at the latest messages keeps those received live that
    /// follow a page going all the way.
    fn replace(&mut self, page: &Page<'_>) {
        let end = page.messages.iter().map(|message| message.id).max();
        let to_end = self.place == WindowPlace::Latest && page.newer == HistoryState::Complete;
        let kept = match end {
            Some(end) if to_end => self
                .messages
                .split_off(&end)
                .into_iter()
                .filter(|(id, _)| *id > end)
                .collect(),
            Some(_) | None => BTreeMap::new(),
        };
        self.messages = kept;
        self.insert(page.messages);
        self.start_reached = page.older == HistoryState::Complete;
        self.settle(page.newer);
    }

    /// Latest messages joined to a window that already touches them: the
    /// start of the channel follows the page if it goes lower than the window.
    fn join(&mut self, page: &Page<'_>) {
        let lowest = page.messages.iter().map(|message| message.id).min();
        if self
            .oldest()
            .is_none_or(|oldest| lowest.is_none_or(|lowest| lowest <= oldest))
        {
            self.start_reached = page.older == HistoryState::Complete;
        }
        self.insert(page.messages);
    }

    fn insert(&mut self, messages: &[ChatMessage]) {
        for message in messages {
            self.messages.insert(message.id, message.clone());
        }
    }

    /// Older page requested outside the manager (`Connection`):
    /// added as is.
    pub(crate) fn add_older(&mut self, messages: &[ChatMessage], older: HistoryState) {
        self.paged = true;
        self.insert(messages);
        self.start_reached = older == HistoryState::Complete;
    }

    /// Message received live: added only to the latest messages;
    /// outside them, it is retained so as not to be missed.
    pub(crate) fn created(&mut self, message: ChatMessage) {
        match self.place {
            WindowPlace::Latest => {
                self.messages.insert(message.id, message);
            }
            WindowPlace::Detached => {
                self.beyond.insert(message.id);
            }
        }
    }

    /// Edited message: replaced if loaded.
    pub(crate) fn edited(&mut self, message: ChatMessage) {
        if let Some(known) = self.messages.get_mut(&message.id) {
            *known = message;
        }
    }

    /// Message pinned or unpinned: its mark follows, if loaded.
    pub(crate) fn pin_changed(&mut self, id: MessageId, pin: PinState) {
        if let Some(known) = self.messages.get_mut(&id) {
            known.pin = pin;
        }
    }

    /// Preview of a loaded message added or removed (F391): it follows,
    /// if loaded.
    pub(crate) fn preview_changed(&mut self, id: MessageId, preview: Option<LinkPreview>) {
        if let Some(known) = self.messages.get_mut(&id) {
            known.link_preview = preview;
        }
    }

    /// Changes each loaded message (line of the quoted message, F212, F213).
    pub(crate) fn each_mut(&mut self, change: impl FnMut(&mut ChatMessage)) {
        self.messages.values_mut().for_each(change);
    }

    /// Deleted message: removed.
    pub(crate) fn deleted(&mut self, id: MessageId) {
        self.messages.remove(&id);
        self.beyond.remove(&id);
    }
}

#[cfg(test)]
mod tests;

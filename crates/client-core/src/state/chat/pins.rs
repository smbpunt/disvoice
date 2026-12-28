//! Pinned messages of a place that I can read, loaded or not (F218): what the
//! button of the header needs. Each `history` page names them all; between
//! two pages, the announced changes are followed. The server never names nor
//! announces one that I cannot read (F55).

use std::collections::{BTreeMap, BTreeSet};

use disvoice_protocol::{ChannelId, MessageId, PinState, PinnedMessages};

use super::ChannelChat;

/// Change of a pinned message, as announced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Pinned,
    Unpinned,
    /// For good: a pin announced after it is ignored (known protocol limit).
    Deleted,
}

/// Pinned messages as last named by the server, then changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct KnownPins {
    /// None yet: no page received.
    readable: Option<BTreeSet<MessageId>>,
    /// Last change announced for each message since the first request: a page
    /// on its way may have been read before it, and several can be, one of
    /// them refused. Every change is announced, so the last one is never older
    /// than a page. `None` as long as no page was requested, and a late one is
    /// then ignored.
    since: Option<BTreeMap<MessageId, Change>>,
}

impl KnownPins {
    /// A page is requested: from now on, what is announced is kept.
    pub(super) fn requested(&mut self) {
        self.since.get_or_insert_default();
    }

    /// `message_deleted`: pinned or not, the server does not say.
    pub(super) fn deleted(&mut self, id: MessageId) {
        self.changed(id, Change::Deleted);
    }

    fn changed(&mut self, id: MessageId, change: Change) {
        let Some(since) = &mut self.since else {
            return;
        };
        if since.get(&id) == Some(&Change::Deleted) {
            return;
        }
        since.insert(id, change);
        if let Some(readable) = &mut self.readable {
            apply(readable, id, change);
        }
    }

    /// A page names the pinned messages: those, corrected by what was
    /// announced. Every page counts, even one that the window does not take:
    /// they come in the order of the requests, the last one is right.
    fn named(&mut self, pins: &PinnedMessages) {
        let Some(since) = &self.since else {
            return;
        };
        let mut readable = pins.as_slice().iter().copied().collect();
        for (id, change) in since {
            apply(&mut readable, *id, *change);
        }
        self.readable = Some(readable);
    }
}

fn apply(readable: &mut BTreeSet<MessageId>, id: MessageId, change: Change) {
    match change {
        Change::Pinned => readable.insert(id),
        Change::Unpinned | Change::Deleted => readable.remove(&id),
    };
}

impl ChannelChat {
    /// Message pinned or unpinned (F219): its mark follows, if it is
    /// loaded.
    pub(crate) fn pin_changed(&mut self, id: MessageId, pin: PinState) {
        self.window.pin_changed(id, pin);
        let change = match pin {
            PinState::Pinned => Change::Pinned,
            PinState::Unpinned => Change::Unpinned,
        };
        self.pins.changed(id, change);
    }

    /// Pinned messages named by a `history` page (F218).
    pub(crate) fn pins_named(&mut self, pins: &PinnedMessages) {
        self.pins.named(pins);
    }
}

/// Is a message pinned in this place, as far as I can read?
#[cfg(any(feature = "share", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlacePins {
    /// The server has not said it yet.
    Unknown,
    /// None.
    Nothing,
    /// At least one.
    Any,
}

impl super::super::ServerState {
    /// Message pinned or unpinned (F219): its mark follows if it is
    /// loaded; an unknown channel is not created for that.
    pub(crate) fn pin_changed(
        &mut self,
        channel_id: ChannelId,
        message_id: MessageId,
        pin: PinState,
    ) {
        if let Some(chat) = self.chats.get_mut(&channel_id) {
            chat.pin_changed(message_id, pin);
        }
    }

    /// Is a message pinned in this place, loaded or not (F218)?
    #[cfg(any(feature = "share", test))]
    pub(crate) fn place_pins(&self, channel_id: ChannelId) -> PlacePins {
        let readable = self
            .chats
            .get(&channel_id)
            .and_then(|chat| chat.pins.readable.as_ref());
        match readable {
            None => PlacePins::Unknown,
            Some(readable) if readable.is_empty() => PlacePins::Nothing,
            Some(_) => PlacePins::Any,
        }
    }
}

#[cfg(test)]
mod tests;

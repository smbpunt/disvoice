//! Pinned-message operations on the storage, to be run in one go
//! on the database thread. Pinning checks the right, the existence and the
//! limit of 50 per channel in the transaction that writes (F217).

use disvoice_protocol::{
    ChannelId, ChatMessage, HISTORY_PAGE_SIZE, HistoryState, MAX_PAGE_BYTES, MAX_PINS_PER_CHANNEL,
    MessageId, PinState, PinnedMessages,
};

use crate::chat::page::{Keep, fit, message_bytes, pins_envelope_bytes};
use crate::chat::place::{ChannelLookup, require_policy, require_readable};
use crate::chat::rules::page;
use crate::chat::store::{ChatError, MessageReader, Requester};
use crate::provisioning::Atomic;
use crate::rights::direct::Use;
use crate::rights::{self, Action, HistoryFloor, authorize, authorize_in};
use crate::storage::StoreError;

/// Reading of pins. A message read through `MessageReader` also carries
/// its own (`ChatMessage.pin`).
pub(crate) trait PinReader {
    /// Number of pinned messages of the channel, all readers combined.
    fn pinned_count(&self, channel: ChannelId) -> Result<usize, StoreError>;
    /// At most `limit` pinned messages of the channel, before `before`
    /// (all if `None`) and after `floor` (all if `None`), from
    /// newest to oldest.
    fn pinned_before(
        &self,
        channel: ChannelId,
        before: Option<MessageId>,
        floor: Option<HistoryFloor>,
        limit: usize,
    ) -> Result<Vec<ChatMessage>, StoreError>;
    /// Identifiers of the pinned messages of the channel after `floor` (all
    /// if `None`), from newest to oldest.
    fn pinned_ids(
        &self,
        channel: ChannelId,
        floor: Option<HistoryFloor>,
    ) -> Result<Vec<MessageId>, StoreError>;
}

/// Writing of pins.
pub(crate) trait PinWriter {
    /// Pins a message that is not pinned.
    fn insert_pin(&mut self, message: MessageId) -> Result<(), StoreError>;
    /// Unpins; `false` if it was not pinned.
    fn delete_pin(&mut self, message: MessageId) -> Result<bool, StoreError>;
}

/// Can a channel carrying `pinned` pins receive one more
/// (F217)?
pub(crate) fn admits(pinned: usize) -> bool {
    pinned < MAX_PINS_PER_CHANNEL
}

/// Pins the message (admins in a channel, F217; any participant in a
/// conversation, F316). Returns its channel, or `None` if it was already
/// pinned (no effect, even at 50).
pub(crate) fn pin<S>(
    store: &mut S,
    requester: Requester,
    id: MessageId,
) -> Result<Option<ChannelId>, ChatError>
where
    S: ChannelLookup + MessageReader + PinReader + PinWriter + Atomic,
{
    store.atomically(|store| {
        let (message, policy) =
            require_readable(store, requester, id, Use::Write(requester.viewer.powers))?;
        authorize_in(requester.viewer.powers, policy, Action::Pin)?;
        if message.pin == PinState::Pinned {
            return Ok(None);
        }
        if !admits(store.pinned_count(message.channel_id)?) {
            return Err(ChatError::PinLimitReached);
        }
        store.insert_pin(id)?;
        Ok(Some(message.channel_id))
    })
}

/// Unpins the message (as `pin`). Returns its channel, or `None` if it was
/// not pinned (no effect).
pub(crate) fn unpin<S>(
    store: &mut S,
    requester: Requester,
    id: MessageId,
) -> Result<Option<ChannelId>, ChatError>
where
    S: ChannelLookup + MessageReader + PinWriter + Atomic,
{
    store.atomically(|store| {
        let (message, policy) = require_readable(store, requester, id, Use::Withdraw)?;
        authorize_in(requester.viewer.powers, policy, Action::Pin)?;
        Ok(store.delete_pin(id)?.then_some(message.channel_id))
    })
}

/// Page of pinned messages ready to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PinsPage {
    /// Readable pinned messages, from newest to oldest.
    pub(crate) messages: Vec<ChatMessage>,
    /// Are there older pinned messages left?
    pub(crate) state: HistoryState,
}

/// Pinned messages of the channel before `before` that `requester` can read (F218):
/// same rights as the history (hidden channel: `NotFound`, guest:
/// `Forbidden`, under the floor: absent), at most 50, bounded in bytes,
/// each with the quoted-message variant chosen for `viewer` (F213).
pub(crate) fn pins<S>(
    store: &S,
    requester: Requester,
    channel: ChannelId,
    before: Option<MessageId>,
) -> Result<PinsPage, ChatError>
where
    S: ChannelLookup + PinReader,
{
    let viewer = requester.viewer;
    let policy = require_policy(store, requester, channel, Use::Read)?;
    authorize(viewer.powers, rights::chat_action(viewer, channel, policy))?;
    let floor = rights::readable_floor(viewer, policy);
    let rows = store.pinned_before(channel, before, floor, HISTORY_PAGE_SIZE + 1)?;
    let (rows, state) = page(rows, HISTORY_PAGE_SIZE);
    let messages: Vec<ChatMessage> = rows
        .into_iter()
        .map(|message| rights::message_for(viewer, policy, message))
        .collect();
    Ok(bounded(messages, state, channel))
}

/// Pinned messages of the channel above `floor`, that of the reader, for
/// their `history` (F218): one they cannot read is not named, nor counted
/// (F55).
pub(crate) fn readable<S: PinReader>(
    store: &S,
    channel: ChannelId,
    floor: Option<HistoryFloor>,
) -> Result<PinnedMessages, StoreError> {
    // 50 per channel at most, whoever reads them (`admits`).
    PinnedMessages::new(store.pinned_ids(channel, floor)?)
        .map_err(|error| StoreError::Corrupt(format!("pins of channel {channel}: {error}")))
}

/// Cuts the page (from newest to oldest) so that the frame fits
/// in `MAX_PAGE_BYTES`, keeping the most recent.
fn bounded(messages: Vec<ChatMessage>, state: HistoryState, channel: ChannelId) -> PinsPage {
    let sizes: Vec<usize> = messages.iter().map(message_bytes).collect();
    let budget = MAX_PAGE_BYTES.saturating_sub(pins_envelope_bytes(channel));
    let kept = fit(&sizes, budget, Keep::First);
    let state = if kept.end < messages.len() {
        HistoryState::More
    } else {
        state
    };
    let mut messages = messages;
    messages.truncate(kept.end);
    PinsPage { messages, state }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F217: the 50th passes, the 51st does not.
    #[test]
    fn fifty_pins_per_channel_at_most() {
        assert!(admits(0));
        assert!(admits(MAX_PINS_PER_CHANNEL - 1));
        assert!(!admits(MAX_PINS_PER_CHANNEL));
        assert!(!admits(MAX_PINS_PER_CHANNEL + 1));
    }
}

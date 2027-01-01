//! Reaction operations on the storage, to be run in one go on the
//! database thread. Each write checks the right, the existence and the
//! limit in the same transaction as the write (F209).

use disvoice_protocol::{
    ChannelAction, ChannelId, Emoji, MAX_REACTORS, MessageId, ReactionChange, ReactionCount,
    Reactor,
};

use super::summary::{self, Reaction};
use crate::chat::place::{ChannelLookup, require_readable};
use crate::chat::store::{ChatError, MessageReader, Requester};
use crate::provisioning::Atomic;
use crate::rights::direct::Use;
use crate::rights::{Action, authorize_in, authorize_there};
use crate::storage::StoreError;

/// Reading of reactions.
pub(crate) trait ReactionReader {
    /// Reactions of the message, from oldest to newest.
    fn reactions_of(&self, message: MessageId) -> Result<Vec<Reaction>, StoreError>;
    /// The first `limit` to have put `emoji` on this message, from first
    /// to last, with their current nickname (F208).
    fn reactors(
        &self,
        message: MessageId,
        emoji: Emoji,
        limit: usize,
    ) -> Result<Vec<Reactor>, StoreError>;
}

/// Writing of reactions.
pub(crate) trait ReactionWriter {
    /// Adds the reaction after the others; `false` if it existed.
    fn insert_reaction(
        &mut self,
        message: MessageId,
        reaction: Reaction,
    ) -> Result<bool, StoreError>;
    /// Removes the reaction; `false` if it did not exist.
    fn delete_reaction(
        &mut self,
        message: MessageId,
        reaction: Reaction,
    ) -> Result<bool, StoreError>;
    /// Removes `emoji` from the message for everyone; `false` if nobody had it.
    fn clear_reaction(&mut self, message: MessageId, emoji: Emoji) -> Result<bool, StoreError>;
}

/// Reaction added or removed, to broadcast (`reaction_changed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Changed {
    /// Channel of the message.
    pub(crate) channel: ChannelId,
    /// Addition or removal.
    pub(crate) change: ReactionChange,
    /// New number of people under the emoji; 0: the badge disappears.
    pub(crate) count: ReactionCount,
}

/// Adds the reaction of `requester` (F207), who reacts in this channel (F605).
/// Already set: `None`, no effect. An emoji the message does not carry yet is
/// refused if it already carries 5 (F209).
pub(crate) fn add<S>(
    store: &mut S,
    requester: Requester,
    id: MessageId,
    emoji: Emoji,
) -> Result<Option<Changed>, ChatError>
where
    S: ChannelLookup + MessageReader + ReactionReader + ReactionWriter + Atomic,
{
    store.atomically(|store| {
        let viewer = requester.viewer;
        let (message, policy) = require_readable(store, requester, id, Use::Write(viewer.powers))?;
        let channel = message.channel_id;
        authorize_there(viewer, channel, policy, ChannelAction::React)?;
        let present = store.reactions_of(id)?;
        let reaction = Reaction {
            emoji,
            user_id: requester.user_id,
        };
        if present.contains(&reaction) {
            return Ok(None);
        }
        if !summary::admits(&present, emoji) {
            return Err(ChatError::ReactionLimitReached);
        }
        store.insert_reaction(id, reaction)?;
        changed(store, channel, id, emoji, ReactionChange::Added)
    })
}

/// Removes the reaction of `requester` (F207). Absent: `None`, no effect.
pub(crate) fn remove<S>(
    store: &mut S,
    requester: Requester,
    id: MessageId,
    emoji: Emoji,
) -> Result<Option<Changed>, ChatError>
where
    S: ChannelLookup + MessageReader + ReactionReader + ReactionWriter + Atomic,
{
    store.atomically(|store| {
        let channel = require_readable(store, requester, id, Use::Withdraw)?
            .0
            .channel_id;
        let reaction = Reaction {
            emoji,
            user_id: requester.user_id,
        };
        if !store.delete_reaction(id, reaction)? {
            return Ok(None);
        }
        changed(store, channel, id, emoji, ReactionChange::Removed)
    })
}

fn changed<S: ReactionReader>(
    store: &S,
    channel: ChannelId,
    id: MessageId,
    emoji: Emoji,
    change: ReactionChange,
) -> Result<Option<Changed>, ChatError> {
    let count = summary::count(&store.reactions_of(id)?, emoji);
    Ok(Some(Changed {
        channel,
        change,
        count,
    }))
}

/// Removes `emoji` from the message for everyone (F210), reserved to admins,
/// refused to everyone in a conversation (F316). Returns the
/// channel of the message, or `None` if nobody had put it.
pub(crate) fn clear<S>(
    store: &mut S,
    requester: Requester,
    id: MessageId,
    emoji: Emoji,
) -> Result<Option<ChannelId>, ChatError>
where
    S: ChannelLookup + MessageReader + ReactionWriter + Atomic,
{
    store.atomically(|store| {
        let (message, policy) = require_readable(store, requester, id, Use::Withdraw)?;
        authorize_in(requester.viewer.powers, policy, Action::ClearReaction)?;
        let channel = message.channel_id;
        Ok(store.clear_reaction(id, emoji)?.then_some(channel))
    })
}

/// The first 50 to have put `emoji` on the message, and their total
/// number (F208); absent emoji: empty list and 0.
pub(crate) fn reactors<S>(
    store: &S,
    requester: Requester,
    id: MessageId,
    emoji: Emoji,
) -> Result<(Vec<Reactor>, ReactionCount), ChatError>
where
    S: ChannelLookup + MessageReader + ReactionReader,
{
    require_readable(store, requester, id, Use::Read)?;
    let users = store.reactors(id, emoji, MAX_REACTORS)?;
    let total = summary::count(&store.reactions_of(id)?, emoji);
    Ok((users, total))
}

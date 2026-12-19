//! Places of chat: a channel of the layout, or a conversation (F315), both
//! designated by a `ChannelId`. What a requester may do there is decided by
//! `rights`, from what the storage says of the place and of their seat.

use disvoice_protocol::{ChannelId, ChatMessage, MessageId, Timestamp, UserId};

use super::store::{ChatError, MessageReader, Requester};
use crate::rights::direct::Seat;
use crate::rights::{self, ChannelPolicy};
use crate::storage::StoreError;

/// What a `ChannelId` designates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChatPlace {
    /// Channel of the layout, with its policy.
    Channel(ChannelPolicy),
    /// Conversation: only its participants reach it (`rights::direct`).
    Conversation,
}

/// Places of chat and the seats of their participants.
pub(crate) trait ChannelLookup {
    /// What `id` designates; `None` if it does not exist.
    fn chat_place(&self, id: ChannelId) -> Result<Option<ChatPlace>, StoreError>;
    /// Seat of `user` in conversation `id`; `None` if they do not take part
    /// in it, or if it is not a conversation.
    fn seat(&self, id: ChannelId, user: UserId) -> Result<Option<Seat>, StoreError>;
    /// Seats of all the participants of conversation `id`; empty for a
    /// channel.
    fn seats(&self, id: ChannelId) -> Result<Vec<Seat>, StoreError>;
}

/// Activity of the conversations (F322, F323, F325).
pub(crate) trait ConversationActivity {
    /// A message was posted at `at` in conversation `id`: its activity moves
    /// to `at`, and it shows again in the list of every participant who hid
    /// it or for whom it had not appeared yet, its author included (F322,
    /// F325: it reappears at the first message that arrives there). Returns
    /// these participants.
    fn record_message(&mut self, id: ChannelId, at: Timestamp) -> Result<Vec<UserId>, StoreError>;
}

/// Policy of place `channel` for `user`: that of a channel of the layout, or
/// that of a conversation for one of its participants; `None` if it does not
/// exist for them (F74, F330).
pub(crate) fn policy_for<S: ChannelLookup>(
    store: &S,
    channel: ChannelId,
    user: UserId,
) -> Result<Option<ChannelPolicy>, StoreError> {
    Ok(match store.chat_place(channel)? {
        None => None,
        Some(ChatPlace::Channel(policy)) => Some(policy),
        Some(ChatPlace::Conversation) => rights::direct::policy(store.seat(channel, user)?),
    })
}

/// Policy of `channel` for `user`; `NotFound` if it does not exist for them.
pub(crate) fn require_policy<S: ChannelLookup>(
    store: &S,
    user: UserId,
    channel: ChannelId,
) -> Result<ChannelPolicy, ChatError> {
    policy_for(store, channel, user)?.ok_or(ChatError::NotFound)
}

pub(super) fn require_message<S: MessageReader>(
    store: &S,
    id: MessageId,
) -> Result<ChatMessage, ChatError> {
    store.message(id)?.ok_or(ChatError::NotFound)
}

/// Message that `requester` can read (F55, F74, F110, F330), with the policy
/// of its place for them; `NotFound` otherwise, like an unknown identifier
/// (see `rights::can_read_message`).
pub(crate) fn require_readable<S>(
    store: &S,
    requester: Requester,
    id: MessageId,
) -> Result<(ChatMessage, ChannelPolicy), ChatError>
where
    S: ChannelLookup + MessageReader,
{
    let message = require_message(store, id)?;
    let policy = require_policy(store, requester.user_id, message.channel_id)?;
    if rights::can_read_message(requester.viewer, policy, id) {
        Ok((message, policy))
    } else {
        Err(ChatError::NotFound)
    }
}

//! Places of chat: a channel of the layout, or a conversation (F315), both
//! designated by a `ChannelId`. What a requester may do there is decided by
//! `rights`, from what the storage says of the place and of their seat.

use disvoice_protocol::{ChannelId, ChatMessage, ConversationKind, MessageId, Timestamp, UserId};

use super::store::{ChatError, MessageReader, Requester};
use crate::rights::direct::{DirectRefusal, Seat, Standing, Use};
use crate::rights::{self, ChannelPolicy, HistoryFloor, Place};
use crate::storage::StoreError;

/// What a `ChannelId` designates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChatPlace {
    /// Channel of the layout, with its policy, which nobody reaches yet.
    Channel(ChannelPolicy),
    /// Conversation of this kind: only its participants reach it
    /// (`rights::direct`).
    Conversation(ConversationKind),
}

/// Places of chat and the seats of their participants.
pub(crate) trait ChannelLookup {
    /// What `id` designates; `None` if it does not exist.
    fn chat_place(&self, id: ChannelId) -> Result<Option<ChatPlace>, StoreError>;
    /// Floor of `user` in channel `id` of the layout, connected or not (F608);
    /// `None` if they do not see it: nothing there is readable by them.
    fn read_since(&self, id: ChannelId, user: UserId) -> Result<Option<HistoryFloor>, StoreError>;
    /// Seat of `user` in conversation `id`; `None` if they do not take part
    /// in it, or if it is not a conversation.
    fn seat(&self, id: ChannelId, user: UserId) -> Result<Option<Seat>, StoreError>;
    /// Seats of all the participants of conversation `id`; empty for a
    /// channel.
    fn seats(&self, id: ChannelId) -> Result<Vec<Seat>, StoreError>;
    /// Standing of `user` in conversation `id` at `now` (F332, F336, F339,
    /// F340); `None` if they do not take part in it.
    fn standing(
        &self,
        id: ChannelId,
        user: UserId,
        now: Timestamp,
    ) -> Result<Option<Standing>, StoreError>;
}

/// Activity of the conversations (F322, F323, F325).
pub(crate) trait ConversationActivity {
    /// A message of `author` was posted at `at` in conversation `id`: its
    /// activity moves to `at`, it is written to for good (F339), and it
    /// shows again in the list of every participant who hid it or for whom
    /// it had not appeared yet, its author included, but not of one who
    /// blocked the author (F322, F325, F337). Returns these participants.
    fn record_message(
        &mut self,
        id: ChannelId,
        post: (Timestamp, UserId),
    ) -> Result<Vec<UserId>, StoreError>;
}

/// Policy of place `channel` for `user`: that of a channel of the layout, with
/// their floor there, or
/// that of a conversation for one of its participants; `None` if it does not
/// exist for them (F74, F330).
pub(crate) fn policy_for<S: ChannelLookup>(
    store: &S,
    channel: ChannelId,
    user: UserId,
) -> Result<Option<ChannelPolicy>, StoreError> {
    Ok(match store.chat_place(channel)? {
        None => None,
        Some(ChatPlace::Channel(policy)) => Some(policy.reached(store.read_since(channel, user)?)),
        Some(ChatPlace::Conversation(_)) => rights::direct::policy(store.seat(channel, user)?),
    })
}

/// May `user` make use `what` at `now` of place `channel`, set by `policy`
/// for them? Always in a channel; in a conversation, as
/// `rights::direct::admit` decides (F332, F336, F339, F340).
pub(crate) fn admit_use<S: ChannelLookup>(
    store: &S,
    (channel, policy): (ChannelId, ChannelPolicy),
    (user, now): (UserId, Timestamp),
    what: Use,
) -> Result<Result<(), DirectRefusal>, StoreError> {
    match policy.place {
        Place::Layout => Ok(Ok(())),
        Place::Conversation(_) => Ok(match store.standing(channel, user, now)? {
            Some(standing) => rights::direct::admit(standing, what),
            // Left in between: it no longer exists for them.
            None => Err(DirectRefusal::Unavailable),
        }),
    }
}

/// Policy of `channel` for the requester, for use `what`; `NotFound` if it
/// does not exist for them, the refusal of the conversation if it refuses
/// this use.
pub(crate) fn require_policy<S: ChannelLookup>(
    store: &S,
    requester: Requester,
    channel: ChannelId,
    what: Use,
) -> Result<ChannelPolicy, ChatError> {
    let policy = policy_for(store, channel, requester.user_id)?.ok_or(ChatError::NotFound)?;
    let user = (requester.user_id, requester.now);
    admit_use(store, (channel, policy), user, what)?.map_err(ChatError::Direct)?;
    Ok(policy)
}

pub(super) fn require_message<S: MessageReader>(
    store: &S,
    id: MessageId,
) -> Result<ChatMessage, ChatError> {
    store.message(id)?.ok_or(ChatError::NotFound)
}

/// Message that `requester` can read (F55, F74, F110, F330), with the policy
/// of its place for them; `NotFound` otherwise, like an unknown identifier
/// (see `rights::can_read_message`). Then the refusal of its conversation if
/// it refuses use `what`.
pub(crate) fn require_readable<S>(
    store: &S,
    requester: Requester,
    id: MessageId,
    what: Use,
) -> Result<(ChatMessage, ChannelPolicy), ChatError>
where
    S: ChannelLookup + MessageReader,
{
    let message = require_message(store, id)?;
    let channel = message.channel_id;
    let policy = policy_for(store, channel, requester.user_id)?.ok_or(ChatError::NotFound)?;
    if !rights::can_read_message(requester.viewer, policy, id) {
        return Err(ChatError::NotFound);
    }
    let user = (requester.user_id, requester.now);
    admit_use(store, (channel, policy), user, what)?.map_err(ChatError::Direct)?;
    Ok((message, policy))
}

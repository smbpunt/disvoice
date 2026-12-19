//! Reactions (F206 to F210): add, remove, removal of an emoji for everyone
//! by an admin, and who reacted. Changes are broadcast only to the
//! sessions that can read the message (scope `Scope::Message`); what
//! depends on the reader ("I reacted") travels only in `history`, or in
//! `reaction_changed`, which names the user.

pub(crate) mod store;
mod summary;

use disvoice_protocol::{Emoji, ErrorCode, MessageId, ServerMessage};

pub(crate) use store::{ReactionReader, ReactionWriter};
pub(crate) use summary::{Reaction, summary};

use super::store::{ChatError, Requester};
use super::{About, broadcast, broadcast_if_changed, current_requester, run, send_to_caller};
use crate::net::Context;
use crate::net::dispatch::Caller;
use crate::storage::SqliteStore;
use store::Changed;

/// Operation on one's own reaction: `store::add` or `store::remove`.
type OwnReactionChange =
    fn(&mut SqliteStore, Requester, MessageId, Emoji) -> Result<Option<Changed>, ChatError>;

/// Adds or removes the caller's reaction, then broadcasts
/// `reaction_changed` to those who can read the message.
async fn change(
    context: &Context,
    caller: Caller,
    message_id: MessageId,
    emoji: Emoji,
    operation: OwnReactionChange,
) -> Result<(), ErrorCode> {
    let requester = current_requester(context, caller).await?;
    let changed = run(context, move |db| {
        operation(db, requester, message_id, emoji)
    })
    .await?;
    let Some(changed) = changed else {
        return Ok(());
    };
    let message = ServerMessage::ReactionChanged {
        channel_id: changed.channel,
        message_id,
        emoji,
        user_id: caller.user_id,
        change: changed.change,
        count: changed.count,
    };
    broadcast(
        context,
        changed.channel,
        About::Message(message_id),
        message,
    )
    .await
}

/// `add_reaction`: adds their reaction (F207, F209).
pub(crate) async fn add(
    context: &Context,
    caller: Caller,
    message_id: MessageId,
    emoji: Emoji,
) -> Result<(), ErrorCode> {
    change(context, caller, message_id, emoji, store::add).await
}

/// `remove_reaction`: removes their reaction (F207).
pub(crate) async fn remove(
    context: &Context,
    caller: Caller,
    message_id: MessageId,
    emoji: Emoji,
) -> Result<(), ErrorCode> {
    change(context, caller, message_id, emoji, store::remove).await
}

/// `clear_reaction`: an admin removes the emoji for everyone (F210), then
/// `reaction_cleared` is broadcast.
pub(crate) async fn clear(
    context: &Context,
    caller: Caller,
    message_id: MessageId,
    emoji: Emoji,
) -> Result<(), ErrorCode> {
    let requester = current_requester(context, caller).await?;
    let cleared = run(context, move |db| {
        store::clear(db, requester, message_id, emoji)
    })
    .await?;
    broadcast_if_changed(context, cleared, message_id, |channel_id| {
        ServerMessage::ReactionCleared {
            channel_id,
            message_id,
            emoji,
        }
    })
    .await
}

/// `fetch_reactors`: sends `reactors` to the requester alone (F208).
pub(crate) async fn reactors(
    context: &Context,
    caller: Caller,
    message_id: MessageId,
    emoji: Emoji,
) -> Result<(), ErrorCode> {
    let requester = current_requester(context, caller).await?;
    let (users, total) = run(context, move |db| {
        store::reactors(db, requester, message_id, emoji)
    })
    .await?;
    let answer = ServerMessage::Reactors {
        message_id,
        emoji,
        users,
        total,
    };
    send_to_caller(context, caller, answer).await
}

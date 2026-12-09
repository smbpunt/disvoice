//! Réactions (F206 à F210) : ajout, retrait, retrait d'un emoji pour tous
//! par un admin, et qui a réagi. Les changements sont diffusés aux seules
//! sessions qui peuvent lire le message (portée `Scope::Message`) ; ce qui
//! dépend du lecteur (« j'ai réagi ») ne voyage que dans `history`, ou dans
//! `reaction_changed`, qui nomme l'utilisateur.

pub(crate) mod store;
mod summary;

use disvoice_protocol::{Emoji, ErrorCode, MessageId, ServerMessage};

pub(crate) use store::{ReactionReader, ReactionWriter};
pub(crate) use summary::{Reaction, summary};

use super::store::{ChatError, Requester};
use super::{broadcast, broadcast_if_changed, current_requester, run, send_to_caller};
use crate::net::Context;
use crate::net::dispatch::Caller;
use crate::storage::SqliteStore;
use store::Changed;

/// Opération sur sa propre réaction : `store::add` ou `store::remove`.
type OwnReactionChange =
    fn(&mut SqliteStore, Requester, MessageId, Emoji) -> Result<Option<Changed>, ChatError>;

/// Ajoute ou retire la réaction de l'appelant, puis diffuse
/// `reaction_changed` à ceux qui peuvent lire le message.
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
    broadcast(context, changed.channel, message_id, message).await
}

/// `add_reaction` : ajoute sa réaction (F207, F209).
pub(crate) async fn add(
    context: &Context,
    caller: Caller,
    message_id: MessageId,
    emoji: Emoji,
) -> Result<(), ErrorCode> {
    change(context, caller, message_id, emoji, store::add).await
}

/// `remove_reaction` : retire sa réaction (F207).
pub(crate) async fn remove(
    context: &Context,
    caller: Caller,
    message_id: MessageId,
    emoji: Emoji,
) -> Result<(), ErrorCode> {
    change(context, caller, message_id, emoji, store::remove).await
}

/// `clear_reaction` : un admin retire l'emoji pour tous (F210), puis
/// `reaction_cleared` est diffusé.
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

/// `fetch_reactors` : envoie `reactors` au seul demandeur (F208).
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

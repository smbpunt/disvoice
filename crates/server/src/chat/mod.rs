//! Chat des canaux (F30–F35) : envoi, modification, suppression, historique
//! et non-lus. Les événements sont diffusés à tous, auteur compris.

mod rules;
mod store;

use disvoice_protocol::{
    ChannelId, ErrorCode, MessageBody, MessageId, ServerMessage, UnreadCount, UserId,
};

#[cfg(test)]
pub(crate) use rules::is_unread;
pub(crate) use store::{ChannelLookup, MessageDraft, MessageReader, MessageWriter, ReadStateStore};

use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Action, authorize};
use crate::storage::SqliteStore;
use store::{ChatError, Requester};

impl From<ChatError> for ErrorCode {
    fn from(error: ChatError) -> Self {
        match error {
            ChatError::NotFound => ErrorCode::NotFound,
            ChatError::Forbidden(denied) => denied.into(),
            ChatError::Store(error) => internal(error),
        }
    }
}

/// Exécute une opération du chat dans le thread de la base.
async fn run<R, F>(context: &Context, job: F) -> Result<R, ErrorCode>
where
    R: Send + 'static,
    F: FnOnce(&mut SqliteStore) -> Result<R, ChatError> + Send + 'static,
{
    context
        .database
        .call(job)
        .await
        .map_err(internal)?
        .map_err(ErrorCode::from)
}

async fn broadcast(context: &Context, message: ServerMessage) -> Result<(), ErrorCode> {
    context.hub.broadcast(message).await.map_err(internal)
}

fn requester(caller: Caller) -> Requester {
    Requester {
        user_id: caller.user_id,
        role: caller.role,
    }
}

/// `send_message` : enregistre puis diffuse `message_created` (F30, F31, F35).
pub(crate) async fn send(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    body: MessageBody,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::Chat)?;
    let draft = MessageDraft {
        channel_id,
        author_id: caller.user_id,
        body,
        created_at: context.clock.now(),
    };
    let message = run(context, move |db| store::send(db, &draft)).await?;
    broadcast(context, ServerMessage::MessageCreated { message }).await
}

/// `edit_message` : modifie son message puis diffuse `message_edited` (F33).
pub(crate) async fn edit(
    context: &Context,
    caller: Caller,
    message_id: MessageId,
    body: MessageBody,
) -> Result<(), ErrorCode> {
    let (requester, now) = (requester(caller), context.clock.now());
    let message = run(context, move |db| {
        store::edit(db, requester, message_id, &body, now)
    })
    .await?;
    broadcast(context, ServerMessage::MessageEdited { message }).await
}

/// `delete_message` : supprime puis diffuse `message_deleted` (F33, F34).
pub(crate) async fn delete(
    context: &Context,
    caller: Caller,
    message_id: MessageId,
) -> Result<(), ErrorCode> {
    let requester = requester(caller);
    let channel_id = run(context, move |db| store::delete(db, requester, message_id)).await?;
    let message = ServerMessage::MessageDeleted {
        channel_id,
        message_id,
    };
    broadcast(context, message).await
}

/// `fetch_history` : envoie la page (`history`) au seul demandeur (F32).
pub(crate) async fn history(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    before: Option<MessageId>,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::Chat)?;
    let (messages, state) = run(context, move |db| store::history(db, channel_id, before)).await?;
    let page = ServerMessage::History {
        channel_id,
        messages,
        state,
    };
    context
        .hub
        .send_to(caller.user_id, page)
        .await
        .map_err(internal)
}

/// `mark_read` : avance le dernier message lu du canal (F35).
pub(crate) async fn mark_read(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    message_id: MessageId,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::Chat)?;
    let user = caller.user_id;
    run(context, move |db| {
        store::mark_read(db, user, channel_id, message_id)
    })
    .await
}

/// Non-lus de l'utilisateur, envoyés dans `welcome` (F35).
pub(crate) async fn unread_for(
    context: &Context,
    user: UserId,
) -> Result<Vec<UnreadCount>, ErrorCode> {
    run(context, move |db| Ok(db.unread_counts(user)?)).await
}

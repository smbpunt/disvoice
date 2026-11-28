//! Chat des canaux (F30–F35, F53–F56) : envoi, modification, suppression,
//! historique et non-lus. Les événements sont diffusés, auteur compris, aux
//! seules sessions qui peuvent lire le message (portée `Scope::Message`).

mod rules;
mod store;

use disvoice_protocol::{
    ChannelId, ErrorCode, MessageBody, MessageId, ServerMessage, UnreadCount, UserId,
};

#[cfg(test)]
pub(crate) use rules::is_unread;
pub(crate) use store::{ChannelLookup, MessageDraft, MessageReader, MessageWriter, ReadStateStore};

use crate::hub::Scope;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::HistoryFloor;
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

/// Diffuse un événement du message `id` à ceux qui peuvent le lire.
async fn broadcast(
    context: &Context,
    channel: ChannelId,
    id: MessageId,
    message: ServerMessage,
) -> Result<(), ErrorCode> {
    let scope = Scope::Message { channel, id };
    context
        .hub
        .broadcast(scope, message)
        .await
        .map_err(internal)
}

fn requester(caller: Caller) -> Requester {
    Requester {
        user_id: caller.user_id,
        viewer: caller.viewer(),
    }
}

/// `send_message` : enregistre puis diffuse `message_created` (F30, F31, F35).
pub(crate) async fn send(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    body: MessageBody,
) -> Result<(), ErrorCode> {
    let draft = MessageDraft {
        channel_id,
        author_id: caller.user_id,
        body,
        created_at: context.clock.now(),
    };
    let viewer = caller.viewer();
    let message = run(context, move |db| store::send(db, viewer, &draft)).await?;
    let id = message.id;
    let created = ServerMessage::MessageCreated { message };
    broadcast(context, channel_id, id, created).await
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
    let channel = message.channel_id;
    let edited = ServerMessage::MessageEdited { message };
    broadcast(context, channel, message_id, edited).await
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
    broadcast(context, channel_id, message_id, message).await
}

/// `fetch_history` : envoie la page (`history`) au seul demandeur (F32).
pub(crate) async fn history(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    before: Option<MessageId>,
) -> Result<(), ErrorCode> {
    let viewer = caller.viewer();
    let (messages, state) = run(context, move |db| {
        store::history(db, viewer, channel_id, before)
    })
    .await?;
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
    let requester = requester(caller);
    run(context, move |db| {
        store::mark_read(db, requester, channel_id, message_id)
    })
    .await
}

/// Non-lus de l'utilisateur, postérieurs à son arrivée (F35, F56), avant
/// filtrage des canaux qu'il ne voit pas.
pub(crate) async fn unread_for(
    context: &Context,
    user: UserId,
    floor: HistoryFloor,
) -> Result<Vec<UnreadCount>, ErrorCode> {
    run(context, move |db| Ok(db.unread_counts(user, floor)?)).await
}

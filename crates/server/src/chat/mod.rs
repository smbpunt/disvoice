//! Chat des canaux (F30–F35, F53–F56) : envoi, modification, suppression,
//! historique, non-lus, mentions (F112, F114–F116, F198), réponses (F211 à
//! F215), réactions (F206 à F210, `reactions`), messages épinglés (F217
//! à F219, `pins`) et recherche (F220 à F224, `search`). Les événements
//! sont diffusés, auteur compris, aux seules sessions qui peuvent lire le
//! message (portée `Scope::Message`), chacune avec la variante du message
//! cité choisie pour elle.

mod history;
mod mentions;
mod page;
pub(crate) mod pins;
pub(crate) mod reactions;
mod replies;
mod rules;
pub(crate) mod search;
mod store;

use disvoice_protocol::{
    ChannelId, ErrorCode, HistoryAnchor, MessageBody, MessageId, ServerMessage, UnreadCount, UserId,
};

pub(crate) use pins::{PinReader, PinWriter};
pub(crate) use reactions::{Reaction, ReactionReader, ReactionWriter};
#[cfg(test)]
pub(crate) use replies::{Notice, notice};
#[cfg(test)]
pub(crate) use rules::is_unread;
pub(crate) use search::SearchReader;
pub(crate) use store::{
    ChannelLookup, MentionDirectory, MentionProfile, MessageDraft, MessageReader, MessageWriter,
    ReadStateStore,
};

use crate::hub::{ChatEvent, OnlineSession, Scope};
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{HistoryFloor, Viewer};
use crate::storage::SqliteStore;
use store::{ChatError, Requester};

impl From<ChatError> for ErrorCode {
    fn from(error: ChatError) -> Self {
        match error {
            ChatError::NotFound => ErrorCode::NotFound,
            ChatError::Forbidden(denied) => denied.into(),
            ChatError::ReactionLimitReached => ErrorCode::ReactionLimitReached,
            ChatError::PinLimitReached => ErrorCode::PinLimitReached,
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

/// Diffuse un message créé ou modifié à ceux qui peuvent le lire (F35,
/// F213).
async fn broadcast_chat(
    context: &Context,
    event: ChatEvent,
    message: disvoice_protocol::ChatMessage,
) -> Result<(), ErrorCode> {
    context
        .hub
        .broadcast_chat(event, message)
        .await
        .map_err(internal)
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

/// Diffuse l'événement `event` du message `id` à ceux qui peuvent le
/// lire, si la requête a changé quelque chose : `changed` porte alors le
/// canal du message ; `None` (requête sans effet), rien n'est diffusé.
async fn broadcast_if_changed(
    context: &Context,
    changed: Option<ChannelId>,
    id: MessageId,
    event: impl FnOnce(ChannelId) -> ServerMessage,
) -> Result<(), ErrorCode> {
    match changed {
        Some(channel) => broadcast(context, channel, id, event(channel)).await,
        None => Ok(()),
    }
}

/// Envoie une réponse au seul appelant (`history`, `reactors`, `pins`).
async fn send_to_caller(
    context: &Context,
    caller: Caller,
    message: ServerMessage,
) -> Result<(), ErrorCode> {
    context
        .hub
        .send_to(caller.user_id, message)
        .await
        .map_err(internal)
}

fn requester(caller: Caller) -> Requester {
    Requester {
        user_id: caller.user_id,
        viewer: caller.viewer(),
    }
}

/// Ce que voit l'appelant selon le registre : rôle courant (un admin
/// rétrogradé n'écrit plus `@tous`) et invitation dans un canal réservé
/// (F110), dont le chat lui est refusé (`forbidden`) plutôt qu'inexistant.
async fn viewer_of(context: &Context, caller: Caller) -> Result<Viewer, ErrorCode> {
    let session = context
        .hub
        .session_of(caller.user_id)
        .await
        .map_err(internal)?;
    Ok(current_viewer(caller.viewer(), session.as_ref()))
}

/// L'appelant, avec ce que le registre sait de lui (`viewer_of`) : rôle
/// courant et invitation dans un canal réservé.
async fn current_requester(context: &Context, caller: Caller) -> Result<Requester, ErrorCode> {
    Ok(Requester {
        viewer: viewer_of(context, caller).await?,
        ..requester(caller)
    })
}

/// Ce que voit la session d'après le registre, plus récent que ce que la
/// session sait d'elle-même ; hors registre (session qui se ferme), ce
/// qu'elle sait.
fn current_viewer(known: Viewer, session: Option<&OnlineSession>) -> Viewer {
    session.map_or(known, OnlineSession::viewer)
}

/// `send_message` : enregistre avec sa cible et ses mentions puis diffuse
/// `message_created` (F30, F31, F35, F112, F211).
pub(crate) async fn send(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    body: MessageBody,
    reply_to: Option<MessageId>,
) -> Result<(), ErrorCode> {
    let draft = MessageDraft {
        channel_id,
        author_id: caller.user_id,
        body,
        created_at: context.clock.now(),
        reply_to,
    };
    let viewer = viewer_of(context, caller).await?;
    let message = run(context, move |db| store::send(db, viewer, &draft)).await?;
    broadcast_chat(context, ChatEvent::Created, message).await
}

/// `edit_message` : modifie son message, recalcule ses mentions puis
/// diffuse `message_edited` (F33, F112).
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
    broadcast_chat(context, ChatEvent::Edited, message).await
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

/// `fetch_history` : envoie la page (`history`) autour de l'ancre au seul
/// demandeur, avec les réactions de ses messages vues par lui (F32, F206,
/// F214).
pub(crate) async fn history(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    anchor: HistoryAnchor,
) -> Result<(), ErrorCode> {
    let requester = current_requester(context, caller).await?;
    let found = run(context, move |db| {
        history::history(db, requester, channel_id, anchor)
    })
    .await?;
    let page = ServerMessage::History {
        channel_id,
        messages: found.messages,
        older: found.older,
        newer: found.newer,
        reactions: found.reactions,
    };
    send_to_caller(context, caller, page).await
}

/// `mark_read` : avance le dernier message lu du canal (F35).
pub(crate) async fn mark_read(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    message_id: MessageId,
) -> Result<(), ErrorCode> {
    let requester = current_requester(context, caller).await?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_protocol::{Nickname, OnlineUser, Role};

    /// F114 : le rôle vient du registre ; un admin rétrogradé dont la
    /// session ne le sait pas encore n'a plus le droit de `@tous`.
    #[test]
    fn the_registry_role_wins_over_the_session_one() {
        let floor = HistoryFloor::new(3);
        let known = Viewer::new(Role::Admin, floor);
        let user = OnlineUser {
            user_id: UserId::new(1).unwrap(),
            nickname: Nickname::new("alice").unwrap(),
            role: Role::Member,
        };
        let session = OnlineSession {
            guest: disvoice_protocol::ChannelId::new(7).ok(),
            ..OnlineSession::new(user, floor)
        };
        let current = current_viewer(known, Some(&session));
        assert_eq!(current.role, Role::Member);
        assert_eq!(current.guest, disvoice_protocol::ChannelId::new(7).ok());
        assert_eq!(current_viewer(known, None), known);
    }
}

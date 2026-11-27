//! Opérations du chat sur le stockage, à exécuter d'un bloc dans le thread
//! de la base. Les traits sont définis ici, côté consommateur.

use disvoice_protocol::{
    ChannelId, ChatMessage, HISTORY_PAGE_SIZE, HistoryState, MessageBody, MessageId, Role,
    Timestamp, UnreadCount, UserId,
};

use super::rules::{advance_read, page};
use crate::rights::{Action, Denied, authorize_on_message};
use crate::storage::StoreError;

/// Existence d'un canal.
pub(crate) trait ChannelLookup {
    /// Le canal existe-t-il ?
    fn channel_exists(&self, id: ChannelId) -> Result<bool, StoreError>;
}

/// Lecture des messages, avec le pseudo courant de leur auteur.
pub(crate) trait MessageReader {
    /// Message par identifiant.
    fn message(&self, id: MessageId) -> Result<Option<ChatMessage>, StoreError>;
    /// Au plus `limit` messages du canal antérieurs à `before` (tous si
    /// `None`), du plus récent au plus ancien.
    fn messages_before(
        &self,
        channel: ChannelId,
        before: Option<MessageId>,
        limit: usize,
    ) -> Result<Vec<ChatMessage>, StoreError>;
}

/// Message à enregistrer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MessageDraft {
    /// Canal.
    pub(crate) channel_id: ChannelId,
    /// Auteur.
    pub(crate) author_id: UserId,
    /// Texte.
    pub(crate) body: MessageBody,
    /// Date d'envoi.
    pub(crate) created_at: Timestamp,
}

/// Écriture des messages.
pub(crate) trait MessageWriter {
    /// Enregistre un message ; son identifiant croît avec le temps.
    fn insert_message(&mut self, draft: &MessageDraft) -> Result<MessageId, StoreError>;
    /// Remplace le texte et note la date de modification (F33).
    fn update_message(
        &mut self,
        id: MessageId,
        body: &MessageBody,
        edited_at: Timestamp,
    ) -> Result<(), StoreError>;
    /// Supprime un message.
    fn delete_message(&mut self, id: MessageId) -> Result<(), StoreError>;
}

/// Dernier message lu par utilisateur et par canal (F35).
pub(crate) trait ReadStateStore {
    /// Dernier message lu dans ce canal.
    fn last_read(&self, user: UserId, channel: ChannelId) -> Result<Option<MessageId>, StoreError>;
    /// Enregistre le dernier message lu.
    fn set_last_read(
        &mut self,
        user: UserId,
        channel: ChannelId,
        message: MessageId,
    ) -> Result<(), StoreError>;
    /// Non-lus de chaque canal qui en a, selon `rules::is_unread`.
    fn unread_counts(&self, user: UserId) -> Result<Vec<UnreadCount>, StoreError>;
}

/// Requête de chat refusée.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ChatError {
    /// Canal ou message inconnu.
    #[error("canal ou message introuvable")]
    NotFound,
    /// Message d'un autre (F33, F34).
    #[error(transparent)]
    Forbidden(#[from] Denied),
    /// Erreur de stockage.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Qui fait la demande.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Requester {
    /// Utilisateur.
    pub(crate) user_id: UserId,
    /// Rôle courant.
    pub(crate) role: Role,
}

fn require_channel<S: ChannelLookup>(store: &S, channel: ChannelId) -> Result<(), ChatError> {
    if store.channel_exists(channel)? {
        Ok(())
    } else {
        Err(ChatError::NotFound)
    }
}

fn require_message<S: MessageReader>(store: &S, id: MessageId) -> Result<ChatMessage, ChatError> {
    store.message(id)?.ok_or(ChatError::NotFound)
}

/// Enregistre un message (F30, F31) et le rend tel qu'il sera diffusé.
pub(crate) fn send<S>(store: &mut S, draft: &MessageDraft) -> Result<ChatMessage, ChatError>
where
    S: ChannelLookup + MessageReader + MessageWriter,
{
    require_channel(store, draft.channel_id)?;
    let id = store.insert_message(draft)?;
    require_message(store, id)
}

/// Modifie le texte d'un message de `requester` (F33).
pub(crate) fn edit<S>(
    store: &mut S,
    requester: Requester,
    id: MessageId,
    body: &MessageBody,
    now: Timestamp,
) -> Result<ChatMessage, ChatError>
where
    S: MessageReader + MessageWriter,
{
    let message = require_message(store, id)?;
    authorize_on_message(
        requester.role,
        requester.user_id,
        message.author_id,
        Action::EditMessage,
    )?;
    store.update_message(id, body, now)?;
    require_message(store, id)
}

/// Supprime un message : le sien, ou n'importe lequel pour un admin (F33,
/// F34). Rend le canal du message.
pub(crate) fn delete<S>(
    store: &mut S,
    requester: Requester,
    id: MessageId,
) -> Result<ChannelId, ChatError>
where
    S: MessageReader + MessageWriter,
{
    let message = require_message(store, id)?;
    authorize_on_message(
        requester.role,
        requester.user_id,
        message.author_id,
        Action::DeleteMessage,
    )?;
    store.delete_message(id)?;
    Ok(message.channel_id)
}

/// Page d'historique de 50 messages au plus, antérieurs à `before` (F32).
pub(crate) fn history<S>(
    store: &S,
    channel: ChannelId,
    before: Option<MessageId>,
) -> Result<(Vec<ChatMessage>, HistoryState), ChatError>
where
    S: ChannelLookup + MessageReader,
{
    require_channel(store, channel)?;
    let rows = store.messages_before(channel, before, HISTORY_PAGE_SIZE + 1)?;
    Ok(page(rows, HISTORY_PAGE_SIZE))
}

/// Marque le canal lu jusqu'à `message`, qui doit en faire partie (F35).
pub(crate) fn mark_read<S>(
    store: &mut S,
    user: UserId,
    channel: ChannelId,
    message: MessageId,
) -> Result<(), ChatError>
where
    S: MessageReader + ReadStateStore,
{
    let found = require_message(store, message)?;
    if found.channel_id != channel {
        return Err(ChatError::NotFound);
    }
    if let Some(read) = advance_read(store.last_read(user, channel)?, message) {
        store.set_last_read(user, channel, read)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;

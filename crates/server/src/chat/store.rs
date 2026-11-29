//! Opérations du chat sur le stockage, à exécuter d'un bloc dans le thread
//! de la base. Les traits sont définis ici, côté consommateur. Ce que
//! l'appelant voit est décidé par `rights` : un canal caché ou un message
//! antérieur à son arrivée n'existe pas pour lui (`NotFound`).

use disvoice_protocol::{
    ChannelId, ChatMessage, HISTORY_PAGE_SIZE, HistoryState, MentionSet, MessageBody, MessageId,
    Nickname, Role, Timestamp, UnreadCount, UserId,
};

use super::mentions::{Mentionable, resolve};
use super::rules::{advance_read, page};
use crate::rights::{
    self, Action, ChannelPolicy, Denied, HistoryFloor, Viewer, authorize, authorize_on_message,
};
use crate::storage::StoreError;

/// Politique des canaux.
pub(crate) trait ChannelLookup {
    /// Historique et accès du canal ; `None` s'il n'existe pas.
    fn channel_policy(&self, id: ChannelId) -> Result<Option<ChannelPolicy>, StoreError>;
}

/// Lecture des messages, avec le pseudo courant de leur auteur.
pub(crate) trait MessageReader {
    /// Message par identifiant.
    fn message(&self, id: MessageId) -> Result<Option<ChatMessage>, StoreError>;
    /// Au plus `limit` messages du canal antérieurs à `before` (tous si
    /// `None`) et postérieurs à `floor` (tous si `None`), du plus récent au
    /// plus ancien.
    fn messages_before(
        &self,
        channel: ChannelId,
        before: Option<MessageId>,
        floor: Option<HistoryFloor>,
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
    /// Supprime un message (et ses mentions).
    fn delete_message(&mut self, id: MessageId) -> Result<(), StoreError>;
    /// Remplace les mentions d'un message (F112, F114).
    fn set_mentions(&mut self, id: MessageId, mentions: &MentionSet) -> Result<(), StoreError>;
}

/// Utilisateur connu, candidat à une mention.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MentionProfile {
    /// Utilisateur.
    pub(crate) user_id: UserId,
    /// Son pseudo.
    pub(crate) nickname: Nickname,
    /// Son rôle et son plancher d'historique, connecté ou non.
    pub(crate) viewer: Viewer,
}

/// Utilisateurs connus, connectés ou non, pour résoudre les mentions.
pub(crate) trait MentionDirectory {
    /// Tous les utilisateurs connus.
    fn mention_profiles(&self) -> Result<Vec<MentionProfile>, StoreError>;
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
    /// Non-lus de chaque canal qui en a, selon `rules::is_unread` : les
    /// messages sous le plancher `floor` ne comptent jamais (F56). Parmi
    /// eux, ceux qui mentionnent `user`, `@tous` compris (F115, F116).
    fn unread_counts(
        &self,
        user: UserId,
        floor: HistoryFloor,
    ) -> Result<Vec<UnreadCount>, StoreError>;
}

/// Requête de chat refusée.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ChatError {
    /// Canal ou message inconnu, ou invisible pour l'appelant.
    #[error("canal ou message introuvable")]
    NotFound,
    /// Refus des droits : message d'un autre (F33, F34), canal caché (F74).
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
    /// Rôle courant et plancher d'historique.
    pub(crate) viewer: Viewer,
}

fn require_policy<S: ChannelLookup>(
    store: &S,
    channel: ChannelId,
) -> Result<ChannelPolicy, ChatError> {
    store.channel_policy(channel)?.ok_or(ChatError::NotFound)
}

fn require_message<S: MessageReader>(store: &S, id: MessageId) -> Result<ChatMessage, ChatError> {
    store.message(id)?.ok_or(ChatError::NotFound)
}

/// Message que `viewer` peut lire (F55, F74) ; `NotFound` sinon.
fn require_readable<S>(store: &S, viewer: Viewer, id: MessageId) -> Result<ChatMessage, ChatError>
where
    S: ChannelLookup + MessageReader,
{
    let message = require_message(store, id)?;
    let policy = require_policy(store, message.channel_id)?;
    if rights::can_read_message(viewer, policy, id) {
        Ok(message)
    } else {
        Err(ChatError::NotFound)
    }
}

/// Mentions de `body`, message `id` d'un canal réglé par `policy`, écrit
/// par `author` de rôle `role` : seuls ceux qui peuvent le lire sont
/// retenus (F112, F114, F116).
fn mentions_of<S: MentionDirectory>(
    store: &S,
    (author, role): (UserId, Role),
    body: &MessageBody,
    policy: ChannelPolicy,
    id: MessageId,
) -> Result<MentionSet, StoreError> {
    if !body.as_str().contains('@') {
        return Ok(MentionSet::none());
    }
    let profiles = store.mention_profiles()?;
    let known: Vec<Mentionable<'_>> = profiles
        .iter()
        .map(|profile| Mentionable {
            user_id: profile.user_id,
            nickname: &profile.nickname,
            can_read: rights::can_read_message(profile.viewer, policy, id),
        })
        .collect();
    let everyone = rights::is_allowed(role, Action::MentionEveryone);
    Ok(resolve(body.as_str(), author, everyone, &known))
}

/// Enregistre un message (F30, F31) et ses mentions, et le rend tel qu'il
/// sera diffusé.
pub(crate) fn send<S>(
    store: &mut S,
    viewer: Viewer,
    draft: &MessageDraft,
) -> Result<ChatMessage, ChatError>
where
    S: ChannelLookup + MessageReader + MessageWriter + MentionDirectory,
{
    let policy = require_policy(store, draft.channel_id)?;
    authorize(
        viewer.role,
        rights::chat_action(viewer, draft.channel_id, policy),
    )?;
    let id = store.insert_message(draft)?;
    let author = (draft.author_id, viewer.role);
    let mentions = mentions_of(store, author, &draft.body, policy, id)?;
    store.set_mentions(id, &mentions)?;
    require_message(store, id)
}

/// Modifie le texte d'un message de `requester` (F33) ; ses mentions sont
/// recalculées.
pub(crate) fn edit<S>(
    store: &mut S,
    requester: Requester,
    id: MessageId,
    body: &MessageBody,
    now: Timestamp,
) -> Result<ChatMessage, ChatError>
where
    S: ChannelLookup + MessageReader + MessageWriter + MentionDirectory,
{
    let message = require_readable(store, requester.viewer, id)?;
    authorize_on_message(
        requester.viewer.role,
        requester.user_id,
        message.author_id,
        Action::EditMessage,
    )?;
    let policy = require_policy(store, message.channel_id)?;
    store.update_message(id, body, now)?;
    let author = (requester.user_id, requester.viewer.role);
    let mentions = mentions_of(store, author, body, policy, id)?;
    store.set_mentions(id, &mentions)?;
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
    S: ChannelLookup + MessageReader + MessageWriter,
{
    let message = require_readable(store, requester.viewer, id)?;
    authorize_on_message(
        requester.viewer.role,
        requester.user_id,
        message.author_id,
        Action::DeleteMessage,
    )?;
    store.delete_message(id)?;
    Ok(message.channel_id)
}

/// Page d'historique de 50 messages au plus, antérieurs à `before` (F32) ;
/// en « depuis l'arrivée », elle s'arrête au plancher de `viewer` (F54).
pub(crate) fn history<S>(
    store: &S,
    viewer: Viewer,
    channel: ChannelId,
    before: Option<MessageId>,
) -> Result<(Vec<ChatMessage>, HistoryState), ChatError>
where
    S: ChannelLookup + MessageReader,
{
    let policy = require_policy(store, channel)?;
    authorize(viewer.role, rights::chat_action(viewer, channel, policy))?;
    let floor = rights::readable_floor(viewer, policy);
    let rows = store.messages_before(channel, before, floor, HISTORY_PAGE_SIZE + 1)?;
    Ok(page(rows, HISTORY_PAGE_SIZE))
}

/// Marque le canal lu jusqu'à `message`, qui doit en faire partie et être
/// lisible par l'appelant (F35, F55).
pub(crate) fn mark_read<S>(
    store: &mut S,
    requester: Requester,
    channel: ChannelId,
    message: MessageId,
) -> Result<(), ChatError>
where
    S: ChannelLookup + MessageReader + ReadStateStore,
{
    let policy = require_policy(store, channel)?;
    let viewer = requester.viewer;
    authorize(viewer.role, rights::chat_action(viewer, channel, policy))?;
    let found = require_readable(store, viewer, message)?;
    if found.channel_id != channel {
        return Err(ChatError::NotFound);
    }
    let user = requester.user_id;
    if let Some(read) = advance_read(store.last_read(user, channel)?, message) {
        store.set_last_read(user, channel, read)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;

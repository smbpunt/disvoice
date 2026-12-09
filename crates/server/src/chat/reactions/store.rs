//! Opérations des réactions sur le stockage, à exécuter d'un bloc dans le
//! thread de la base. Chaque écriture vérifie le droit, l'existence et la
//! limite dans la même transaction que l'écriture (F209).

use disvoice_protocol::{
    ChannelId, Emoji, MAX_REACTORS, MessageId, ReactionChange, ReactionCount, Reactor,
};

use super::summary::{self, Reaction};
use crate::chat::store::{ChannelLookup, ChatError, MessageReader, Requester, require_readable};
use crate::provisioning::Atomic;
use crate::rights::{Action, authorize};
use crate::storage::StoreError;

/// Lecture des réactions.
pub(crate) trait ReactionReader {
    /// Réactions du message, de la plus ancienne à la plus récente.
    fn reactions_of(&self, message: MessageId) -> Result<Vec<Reaction>, StoreError>;
    /// Les `limit` premiers à avoir mis `emoji` sur ce message, du premier
    /// au dernier, avec leur pseudo courant (F208).
    fn reactors(
        &self,
        message: MessageId,
        emoji: Emoji,
        limit: usize,
    ) -> Result<Vec<Reactor>, StoreError>;
}

/// Écriture des réactions.
pub(crate) trait ReactionWriter {
    /// Ajoute la réaction après les autres ; `false` si elle existait.
    fn insert_reaction(
        &mut self,
        message: MessageId,
        reaction: Reaction,
    ) -> Result<bool, StoreError>;
    /// Retire la réaction ; `false` si elle n'existait pas.
    fn delete_reaction(
        &mut self,
        message: MessageId,
        reaction: Reaction,
    ) -> Result<bool, StoreError>;
    /// Retire `emoji` du message pour tous ; `false` si personne ne l'avait.
    fn clear_reaction(&mut self, message: MessageId, emoji: Emoji) -> Result<bool, StoreError>;
}

/// Réaction ajoutée ou retirée, à diffuser (`reaction_changed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Changed {
    /// Canal du message.
    pub(crate) channel: ChannelId,
    /// Ajout ou retrait.
    pub(crate) change: ReactionChange,
    /// Nouveau nombre de personnes sous l'emoji ; 0 : la pastille disparaît.
    pub(crate) count: ReactionCount,
}

/// Ajoute la réaction de `requester` (F207). Déjà mise : `None`, sans
/// effet. Un emoji que le message ne porte pas encore est refusé s'il en
/// porte déjà 5 (F209).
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
        let channel = require_readable(store, requester.viewer, id)?.channel_id;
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

/// Retire la réaction de `requester` (F207). Absente : `None`, sans effet.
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
        let channel = require_readable(store, requester.viewer, id)?.channel_id;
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

/// Retire `emoji` du message pour tous (F210), réservé aux admins. Rend le
/// canal du message, ou `None` si personne ne l'avait mis.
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
        let channel = require_readable(store, requester.viewer, id)?.channel_id;
        authorize(requester.viewer.role, Action::ClearReaction)?;
        Ok(store.clear_reaction(id, emoji)?.then_some(channel))
    })
}

/// Les 50 premiers à avoir mis `emoji` sur le message, et leur nombre
/// total (F208) ; emoji absent : liste vide et 0.
pub(crate) fn reactors<S>(
    store: &S,
    requester: Requester,
    id: MessageId,
    emoji: Emoji,
) -> Result<(Vec<Reactor>, ReactionCount), ChatError>
where
    S: ChannelLookup + MessageReader + ReactionReader,
{
    require_readable(store, requester.viewer, id)?;
    let users = store.reactors(id, emoji, MAX_REACTORS)?;
    let total = summary::count(&store.reactions_of(id)?, emoji);
    Ok((users, total))
}

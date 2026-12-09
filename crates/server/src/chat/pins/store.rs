//! Opérations des messages épinglés sur le stockage, à exécuter d'un bloc
//! dans le thread de la base. Épingler vérifie le droit, l'existence et la
//! limite de 50 par canal dans la transaction qui écrit (F217).

use disvoice_protocol::{
    ChannelId, ChatMessage, HISTORY_PAGE_SIZE, HistoryState, MAX_PAGE_BYTES, MAX_PINS_PER_CHANNEL,
    MessageId, PinState,
};

use crate::chat::page::{Keep, fit, message_bytes, pins_envelope_bytes};
use crate::chat::rules::page;
use crate::chat::store::{
    ChannelLookup, ChatError, MessageReader, Requester, require_policy, require_readable,
};
use crate::provisioning::Atomic;
use crate::rights::{self, Action, HistoryFloor, Viewer, authorize};
use crate::storage::StoreError;

/// Lecture des épingles. Un message lu par `MessageReader` porte aussi la
/// sienne (`ChatMessage.pin`).
pub(crate) trait PinReader {
    /// Nombre de messages épinglés du canal, tous lecteurs confondus.
    fn pinned_count(&self, channel: ChannelId) -> Result<usize, StoreError>;
    /// Au plus `limit` messages épinglés du canal, antérieurs à `before`
    /// (tous si `None`) et postérieurs à `floor` (tous si `None`), du plus
    /// récent au plus ancien.
    fn pinned_before(
        &self,
        channel: ChannelId,
        before: Option<MessageId>,
        floor: Option<HistoryFloor>,
        limit: usize,
    ) -> Result<Vec<ChatMessage>, StoreError>;
}

/// Écriture des épingles.
pub(crate) trait PinWriter {
    /// Épingle un message qui ne l'est pas.
    fn insert_pin(&mut self, message: MessageId) -> Result<(), StoreError>;
    /// Désépingle ; `false` s'il ne l'était pas.
    fn delete_pin(&mut self, message: MessageId) -> Result<bool, StoreError>;
}

/// Un canal qui porte `pinned` épinglés peut-il en recevoir un de plus
/// (F217) ?
pub(crate) fn admits(pinned: usize) -> bool {
    pinned < MAX_PINS_PER_CHANNEL
}

/// Épingle le message (admins, F217). Rend son canal, ou `None` s'il était
/// déjà épinglé (sans effet, même à 50).
pub(crate) fn pin<S>(
    store: &mut S,
    requester: Requester,
    id: MessageId,
) -> Result<Option<ChannelId>, ChatError>
where
    S: ChannelLookup + MessageReader + PinReader + PinWriter + Atomic,
{
    store.atomically(|store| {
        let message = require_readable(store, requester.viewer, id)?;
        authorize(requester.viewer.role, Action::Pin)?;
        if message.pin == PinState::Pinned {
            return Ok(None);
        }
        if !admits(store.pinned_count(message.channel_id)?) {
            return Err(ChatError::PinLimitReached);
        }
        store.insert_pin(id)?;
        Ok(Some(message.channel_id))
    })
}

/// Désépingle le message (admins, F217). Rend son canal, ou `None` s'il
/// n'était pas épinglé (sans effet).
pub(crate) fn unpin<S>(
    store: &mut S,
    requester: Requester,
    id: MessageId,
) -> Result<Option<ChannelId>, ChatError>
where
    S: ChannelLookup + MessageReader + PinWriter + Atomic,
{
    store.atomically(|store| {
        let channel = require_readable(store, requester.viewer, id)?.channel_id;
        authorize(requester.viewer.role, Action::Pin)?;
        Ok(store.delete_pin(id)?.then_some(channel))
    })
}

/// Page d'épinglés prête à envoyer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PinsPage {
    /// Épinglés lisibles, du plus récent au plus ancien.
    pub(crate) messages: Vec<ChatMessage>,
    /// Reste-t-il des épinglés plus anciens ?
    pub(crate) state: HistoryState,
}

/// Épinglés du canal antérieurs à `before` que `viewer` peut lire (F218) :
/// mêmes droits que l'historique (canal caché : `NotFound`, invité :
/// `Forbidden`, sous le plancher : absents), au plus 50, bornés en octets,
/// chacun avec la variante du message cité choisie pour `viewer` (F213).
pub(crate) fn pins<S>(
    store: &S,
    viewer: Viewer,
    channel: ChannelId,
    before: Option<MessageId>,
) -> Result<PinsPage, ChatError>
where
    S: ChannelLookup + PinReader,
{
    let policy = require_policy(store, channel)?;
    authorize(viewer.role, rights::chat_action(viewer, channel, policy))?;
    let floor = rights::readable_floor(viewer, policy);
    let rows = store.pinned_before(channel, before, floor, HISTORY_PAGE_SIZE + 1)?;
    let (rows, state) = page(rows, HISTORY_PAGE_SIZE);
    let messages: Vec<ChatMessage> = rows
        .into_iter()
        .map(|message| rights::message_for(viewer, policy, message))
        .collect();
    Ok(bounded(messages, state, channel))
}

/// Coupe la page (du plus récent au plus ancien) pour que la trame tienne
/// dans `MAX_PAGE_BYTES`, en gardant les plus récents.
fn bounded(messages: Vec<ChatMessage>, state: HistoryState, channel: ChannelId) -> PinsPage {
    let sizes: Vec<usize> = messages.iter().map(message_bytes).collect();
    let budget = MAX_PAGE_BYTES.saturating_sub(pins_envelope_bytes(channel));
    let kept = fit(&sizes, budget, Keep::First);
    let state = if kept.end < messages.len() {
        HistoryState::More
    } else {
        state
    };
    let mut messages = messages;
    messages.truncate(kept.end);
    PinsPage { messages, state }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F217 : le 50ᵉ passe, le 51ᵉ non.
    #[test]
    fn fifty_pins_per_channel_at_most() {
        assert!(admits(0));
        assert!(admits(MAX_PINS_PER_CHANNEL - 1));
        assert!(!admits(MAX_PINS_PER_CHANNEL));
        assert!(!admits(MAX_PINS_PER_CHANNEL + 1));
    }
}

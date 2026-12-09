//! Historique ancré (F32, F214) : une page de messages autour d'une ancre
//! (`latest`, `before`, `after`, `around`), bornée à 50 messages et à
//! `MAX_PAGE_BYTES`, avec ce qu'il reste de chaque côté, pour chaque
//! réponse la variante du message cité que le demandeur peut voir (F213),
//! et les réactions des messages vues par lui (F206), comptées dans la
//! taille de la page.
//! À exécuter d'un bloc dans le thread de la base.

use disvoice_protocol::{
    ChannelId, ChatMessage, HISTORY_PAGE_SIZE, HistoryAnchor, HistoryState, MAX_PAGE_BYTES,
    MessageId, MessageReaction, UserId,
};

use super::page::{Keep, fit, history_envelope_bytes, message_with_reactions_bytes};
use super::reactions::{ReactionReader, summary};
use super::rules::page;
use super::store::{
    ChannelLookup, ChatError, MessageReader, Requester, require_policy, require_readable,
};
use crate::rights::{self, HistoryFloor, authorize};

/// Messages pris avant le message visé par `around`.
const AROUND_BEFORE: usize = 25;
/// Messages pris après le message visé par `around`.
const AROUND_AFTER: usize = HISTORY_PAGE_SIZE - AROUND_BEFORE - 1;

/// Page d'historique prête à envoyer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HistoryPage {
    /// Messages, du plus récent au plus ancien.
    pub(crate) messages: Vec<ChatMessage>,
    /// Reste-t-il des messages plus anciens ?
    pub(crate) older: HistoryState,
    /// Reste-t-il des messages plus récents ?
    pub(crate) newer: HistoryState,
    /// Réactions des messages de la page, dans l'ordre des messages, puis
    /// par la plus ancienne réaction encore présente.
    pub(crate) reactions: Vec<MessageReaction>,
}

/// Fenêtre lue en base, du plus ancien au plus récent, avant la coupe en
/// octets.
struct Window {
    messages: Vec<ChatMessage>,
    older: HistoryState,
    newer: HistoryState,
    keep: Keep,
}

/// Où lire : canal, plancher de `viewer` en « depuis l'arrivée » (F54).
#[derive(Clone, Copy)]
struct Source {
    channel: ChannelId,
    floor: Option<HistoryFloor>,
}

/// Page d'historique du canal autour de `anchor`, vue par `requester`.
pub(crate) fn history<S>(
    store: &S,
    requester: Requester,
    channel: ChannelId,
    anchor: HistoryAnchor,
) -> Result<HistoryPage, ChatError>
where
    S: ChannelLookup + MessageReader + ReactionReader,
{
    let viewer = requester.viewer;
    let policy = require_policy(store, channel)?;
    authorize(viewer.role, rights::chat_action(viewer, channel, policy))?;
    let source = Source {
        channel,
        floor: rights::readable_floor(viewer, policy),
    };
    let mut window = match anchor {
        HistoryAnchor::Latest => before(store, source, None)?,
        HistoryAnchor::Before { message_id } => before(store, source, Some(message_id))?,
        HistoryAnchor::After { message_id } => after(store, source, message_id)?,
        HistoryAnchor::Around { message_id } => {
            let target = require_readable(store, viewer, message_id)?;
            if target.channel_id != channel {
                return Err(ChatError::NotFound);
            }
            around(store, source, target)?
        }
    };
    // Variante du message cité choisie pour le demandeur (F213), avant la
    // coupe en octets : le texte cité compte dans la taille de la page.
    window.messages = window
        .messages
        .into_iter()
        .map(|message| rights::message_for(viewer, policy, message))
        .collect();
    let reactions = reactions_of(store, &window.messages, requester.user_id)?;
    Ok(bounded(window, reactions, history_envelope_bytes(channel)))
}

/// Pastilles de chaque message de la fenêtre, vues par `reader`.
fn reactions_of<S: ReactionReader>(
    store: &S,
    messages: &[ChatMessage],
    reader: UserId,
) -> Result<Vec<Vec<MessageReaction>>, ChatError> {
    messages
        .iter()
        .map(|message| {
            Ok(summary(
                message.id,
                &store.reactions_of(message.id)?,
                reader,
            ))
        })
        .collect()
}

/// Les 50 messages qui précèdent `bound` (les plus récents sans borne).
fn before<S: MessageReader>(
    store: &S,
    source: Source,
    bound: Option<MessageId>,
) -> Result<Window, ChatError> {
    let rows = store.messages_before(source.channel, bound, source.floor, HISTORY_PAGE_SIZE + 1)?;
    let (mut messages, older) = page(rows, HISTORY_PAGE_SIZE);
    // Sans borne, rien n'est plus récent ; avec, la page contient tout ce
    // qui la sépare de la borne : reste ce qui suit le plus récent reçu.
    let newer = match (bound, messages.first()) {
        (None, _) => HistoryState::Complete,
        (Some(_), Some(newest)) => {
            remains(store.messages_after(source.channel, newest.id, source.floor, 1)?)
        }
        (Some(_), None) => remains(store.messages_before(source.channel, None, source.floor, 1)?),
    };
    messages.reverse();
    Ok(Window {
        messages,
        older,
        newer,
        keep: Keep::Last,
    })
}

/// Les 50 messages qui suivent immédiatement `bound`.
fn after<S: MessageReader>(
    store: &S,
    source: Source,
    bound: MessageId,
) -> Result<Window, ChatError> {
    let mut messages =
        store.messages_after(source.channel, bound, source.floor, HISTORY_PAGE_SIZE + 1)?;
    let newer = if messages.len() > HISTORY_PAGE_SIZE {
        messages.truncate(HISTORY_PAGE_SIZE);
        HistoryState::More
    } else {
        HistoryState::Complete
    };
    let oldest = messages.first().map(|message| message.id);
    let older = remains(store.messages_before(source.channel, oldest, source.floor, 1)?);
    Ok(Window {
        messages,
        older,
        newer,
        keep: Keep::First,
    })
}

/// Le message visé, les 25 d'avant et les 24 d'après au plus.
fn around<S: MessageReader>(
    store: &S,
    source: Source,
    target: ChatMessage,
) -> Result<Window, ChatError> {
    let rows = store.messages_before(
        source.channel,
        Some(target.id),
        source.floor,
        AROUND_BEFORE + 1,
    )?;
    let (mut messages, older) = page(rows, AROUND_BEFORE);
    messages.reverse();
    let index = messages.len();
    let next = store.messages_after(source.channel, target.id, source.floor, AROUND_AFTER + 1)?;
    let newer = if next.len() > AROUND_AFTER {
        HistoryState::More
    } else {
        HistoryState::Complete
    };
    messages.push(target);
    messages.extend(next.into_iter().take(AROUND_AFTER));
    Ok(Window {
        messages,
        older,
        newer,
        keep: Keep::Around(index),
    })
}

/// `More` s'il reste au moins un message.
fn remains(rows: Vec<ChatMessage>) -> HistoryState {
    if rows.is_empty() {
        HistoryState::Complete
    } else {
        HistoryState::More
    }
}

/// Coupe la fenêtre, réactions jointes comprises (`reactions`, une liste
/// par message), pour que la trame tienne dans `MAX_PAGE_BYTES` ; un côté
/// coupé garde des messages (`More`). Rend la page du plus récent au plus
/// ancien.
fn bounded(window: Window, reactions: Vec<Vec<MessageReaction>>, envelope: usize) -> HistoryPage {
    let sizes: Vec<usize> = window
        .messages
        .iter()
        .zip(&reactions)
        .map(|(message, reactions)| message_with_reactions_bytes(message, reactions))
        .collect();
    let budget = MAX_PAGE_BYTES.saturating_sub(envelope);
    let kept = fit(&sizes, budget, window.keep);
    let cut = |cut: bool, state| if cut { HistoryState::More } else { state };
    let older = cut(kept.start > 0, window.older);
    let newer = cut(kept.end < window.messages.len(), window.newer);
    let mut pairs: Vec<(ChatMessage, Vec<MessageReaction>)> = window
        .messages
        .into_iter()
        .zip(reactions)
        .skip(kept.start)
        .take(kept.len())
        .collect();
    pairs.reverse();
    let (messages, reactions): (Vec<_>, Vec<Vec<_>>) = pairs.into_iter().unzip();
    HistoryPage {
        messages,
        older,
        newer,
        reactions: reactions.into_iter().flatten().collect(),
    }
}

// Tests : `chat/store/tests/anchors.rs`, sur les deux stockages.

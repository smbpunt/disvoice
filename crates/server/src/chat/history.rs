//! Anchored history (F32, F214): a page of messages around an anchor
//! (`latest`, `before`, `after`, `around`), bounded to 50 messages and to
//! `MAX_PAGE_BYTES`, with what remains on each side, for each
//! reply the variant of the quoted message the requester can see (F213),
//! the reactions of the messages as seen by them (F206), and the pinned
//! messages they can read (F218), counted in the size of the page.
//! To be run in one go on the database thread.

use disvoice_protocol::{
    ChannelId, ChatMessage, HISTORY_PAGE_SIZE, HistoryAnchor, HistoryState, MAX_PAGE_BYTES,
    MessageId, MessageReaction, PinnedMessages, UserId,
};

use super::page::{Keep, fit, history_envelope_bytes, message_with_reactions_bytes};
use super::pins::store::{PinReader, readable};
use super::place::{ChannelLookup, require_policy, require_readable};
use super::reactions::{ReactionReader, summary};
use super::rules::page;
use super::store::{ChatError, MessageReader, Requester};
use crate::rights::direct::Use;
use crate::rights::{self, HistoryFloor, authorize};

/// Messages taken before the message targeted by `around`.
const AROUND_BEFORE: usize = 25;
/// Messages taken after the message targeted by `around`.
const AROUND_AFTER: usize = HISTORY_PAGE_SIZE - AROUND_BEFORE - 1;

/// History page ready to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HistoryPage {
    /// Messages, from newest to oldest.
    pub(crate) messages: Vec<ChatMessage>,
    /// Are there older messages left?
    pub(crate) older: HistoryState,
    /// Are there newer messages left?
    pub(crate) newer: HistoryState,
    /// Reactions of the messages of the page, in the order of the messages, then
    /// by oldest reaction still present.
    pub(crate) reactions: Vec<MessageReaction>,
    /// Pinned messages of the channel that the reader can read, on this page
    /// or not (F218).
    pub(crate) pins: PinnedMessages,
}

/// Window read from the database, from oldest to newest, before the cut in
/// bytes.
struct Window {
    messages: Vec<ChatMessage>,
    older: HistoryState,
    newer: HistoryState,
    keep: Keep,
}

/// Where to read: channel, floor of `viewer` in "since arrival" (F54).
#[derive(Clone, Copy)]
struct Source {
    channel: ChannelId,
    floor: Option<HistoryFloor>,
}

/// History page of the channel around `anchor`, seen by `requester`.
pub(crate) fn history<S>(
    store: &S,
    requester: Requester,
    channel: ChannelId,
    anchor: HistoryAnchor,
) -> Result<HistoryPage, ChatError>
where
    S: ChannelLookup + MessageReader + ReactionReader + PinReader,
{
    let viewer = requester.viewer;
    let policy = require_policy(store, requester, channel, Use::Read)?;
    authorize(viewer.powers, rights::chat_action(viewer, channel, policy))?;
    let source = Source {
        channel,
        floor: rights::readable_floor(viewer, policy),
    };
    let mut window = match anchor {
        HistoryAnchor::Latest => before(store, source, None)?,
        HistoryAnchor::Before { message_id } => before(store, source, Some(message_id))?,
        HistoryAnchor::After { message_id } => after(store, source, message_id)?,
        HistoryAnchor::Around { message_id } => {
            let (target, _) = require_readable(store, requester, message_id, Use::Read)?;
            if target.channel_id != channel {
                return Err(ChatError::NotFound);
            }
            around(store, source, target)?
        }
    };
    // Variant of the quoted message chosen for the requester (F213), before the
    // cut in bytes: the quoted text counts in the size of the page.
    window.messages = window
        .messages
        .into_iter()
        .map(|message| rights::message_for(viewer, policy, message))
        .collect();
    let reactions = reactions_of(store, &window.messages, requester.user_id)?;
    let pins = readable(store, channel, source.floor)?;
    Ok(bounded(window, reactions, channel, pins))
}

/// Badges of each message of the window, seen by `reader`.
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

/// The 50 messages preceding `bound` (the most recent without a bound).
fn before<S: MessageReader>(
    store: &S,
    source: Source,
    bound: Option<MessageId>,
) -> Result<Window, ChatError> {
    let rows = store.messages_before(source.channel, bound, source.floor, HISTORY_PAGE_SIZE + 1)?;
    let (mut messages, older) = page(rows, HISTORY_PAGE_SIZE);
    // Without a bound, nothing is more recent; with one, the page contains everything
    // that separates it from the bound: what remains is what follows the most recent received.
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

/// The 50 messages immediately following `bound`.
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

/// The targeted message, the 25 before and the 24 after at most.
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

/// `More` if at least one message remains.
fn remains(rows: Vec<ChatMessage>) -> HistoryState {
    if rows.is_empty() {
        HistoryState::Complete
    } else {
        HistoryState::More
    }
}

/// Cuts the window, joined reactions included (`reactions`, one list
/// per message), so that the frame fits in `MAX_PAGE_BYTES`; a cut
/// side keeps messages (`More`). Returns the page from newest to
/// oldest.
fn bounded(
    window: Window,
    reactions: Vec<Vec<MessageReaction>>,
    channel: ChannelId,
    pins: PinnedMessages,
) -> HistoryPage {
    let sizes: Vec<usize> = window
        .messages
        .iter()
        .zip(&reactions)
        .map(|(message, reactions)| message_with_reactions_bytes(message, reactions))
        .collect();
    let budget = MAX_PAGE_BYTES.saturating_sub(history_envelope_bytes(channel, pins.clone()));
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
        pins,
    }
}

// Tests: `chat/store/tests/anchors.rs`, on both storages.

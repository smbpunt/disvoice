//! Search on the storage, to be run in one go on the database
//! thread: what the requester can search comes from `rights` and is
//! applied by the storage before the page limit; each result
//! is re-checked by the pure rule (`Query::matches`).

use std::collections::HashMap;

use disvoice_protocol::{
    ChannelId, ChatMessage, HistoryState, MAX_PAGE_BYTES, MessageId, SEARCH_PAGE_SIZE, SearchQuery,
    SearchScope,
};
use disvoice_text::Query;

use crate::chat::page::{Keep, fit, message_bytes, search_envelope_bytes};
use crate::chat::place::{ChannelLookup, require_policy};
use crate::chat::rules::page;
use crate::chat::searchable_text;
use crate::chat::store::{ChatError, Requester};
use crate::rights::direct::Use;
use crate::rights::{self, ChannelPolicy, Searchable, Viewer};
use crate::server_info::LayoutStore;
use crate::storage::StoreError;

/// Reading of the search index.
pub(crate) trait SearchReader {
    /// At most `limit` messages matching `query` (F221), that
    /// `within` admits, before `before` (all if `None`), from
    /// newest to oldest. The `within` filter is applied before the
    /// limit: a page is never hollowed out by the rights.
    fn search_messages(
        &self,
        query: &Query,
        within: &Searchable,
        before: Option<MessageId>,
        limit: usize,
    ) -> Result<Vec<ChatMessage>, StoreError>;
}

/// Page of results ready to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchPage {
    /// Results, from newest to oldest.
    pub(crate) messages: Vec<ChatMessage>,
    /// Are there older results left?
    pub(crate) state: HistoryState,
}

impl SearchPage {
    /// Empty page, nothing more.
    fn empty() -> Self {
        Self {
            messages: Vec::new(),
            state: HistoryState::Complete,
        }
    }
}

/// Results of `query` in `scope` before `before`, seen by
/// `requester` (F221 to F223): at most 25, bounded in bytes, each with the
/// quoted-message variant chosen for them (F213). The rights are re-read
/// at each page. A search without a usable word returns an empty page.
/// "This channel" also searches a conversation of the requester; the whole
/// server never searches one (F316).
pub(crate) fn search<S>(
    store: &S,
    requester: Requester,
    scope: SearchScope,
    query: &SearchQuery,
    before: Option<MessageId>,
) -> Result<SearchPage, ChatError>
where
    S: LayoutStore + ChannelLookup + SearchReader,
{
    let viewer = requester.viewer;
    let places = Places::of(store, requester, scope)?;
    let within = places.searchable(viewer)?;
    let query = Query::new(query.as_str());
    if query.is_empty() || within.is_empty() {
        return Ok(SearchPage::empty());
    }
    let (rows, state) = checked_page(store, &query, &within, before)?;
    let messages = rows
        .into_iter()
        .filter_map(|message| {
            let policy = places.policy(message.channel_id)?;
            Some(rights::message_for(viewer, policy, message))
        })
        .collect();
    Ok(bounded(messages, state))
}

/// Where a search looks: one place of chat, or the layout.
enum Places {
    /// "This channel": a channel or a conversation of the requester.
    One(ChannelId, ChannelPolicy),
    /// "The whole server": the channels of the layout, as the requester reaches
    /// them.
    Server(HashMap<ChannelId, ChannelPolicy>),
}

impl Places {
    /// Places of `scope` for `user`; an unknown targeted place is not found.
    fn of<S: LayoutStore + ChannelLookup>(
        store: &S,
        requester: Requester,
        scope: SearchScope,
    ) -> Result<Self, ChatError> {
        Ok(match scope {
            SearchScope::Channel { channel_id } => {
                let policy = require_policy(store, requester, channel_id, Use::Read)?;
                Places::One(channel_id, policy)
            }
            SearchScope::Server => {
                let channels = store.channels_now()?;
                let reached = channels.iter().map(|(channel, rules)| {
                    let access = store.read_since(channel.id, requester.user_id)?;
                    Ok((channel.id, rules.policy.reached(access)))
                });
                Places::Server(reached.collect::<Result<_, StoreError>>()?)
            }
        })
    }

    /// What `viewer` can search there; the rights of one place are those of
    /// its history.
    fn searchable(&self, viewer: Viewer) -> Result<Searchable, ChatError> {
        match self {
            Places::One(channel, policy) => {
                Ok(rights::search_in_channel(viewer, *channel, *policy)?)
            }
            Places::Server(channels) => {
                let channels = channels.iter().map(|(id, policy)| (*id, *policy));
                Ok(rights::search_on_server(viewer, channels))
            }
        }
    }

    /// Policy of a place searched; `None` for any other.
    fn policy(&self, channel: ChannelId) -> Option<ChannelPolicy> {
        match self {
            Places::One(one, policy) => (*one == channel).then_some(*policy),
            Places::Server(channels) => channels.get(&channel).copied(),
        }
    }
}

/// At most 25 rows read from the index, re-checked by the pure rule and
/// by the rights. The state comes from the index: `more` as soon as it returned a
/// 26th row, even if the re-check discards it. A discarded row does not
/// make anything skip: the next page (`before` = last returned result)
/// re-reads it and discards it again. If all rows read are
/// discarded and some remain, reading continues after the last one read,
/// so as never to return an empty page marked `more`.
fn checked_page<S: SearchReader>(
    store: &S,
    query: &Query,
    within: &Searchable,
    mut before: Option<MessageId>,
) -> Result<(Vec<ChatMessage>, HistoryState), StoreError> {
    loop {
        let rows = store.search_messages(query, within, before, SEARCH_PAGE_SIZE + 1)?;
        let (read, state) = page(rows, SEARCH_PAGE_SIZE);
        let last_read = read.last().map(|message| message.id);
        let total = read.len();
        let kept: Vec<ChatMessage> = read
            .into_iter()
            .filter(|message| query.matches(&searchable_text(&message.content)))
            .filter(|message| within.admits(message.channel_id, message.id))
            .collect();
        if kept.len() < total {
            tracing::warn!("search: {} index rows discarded", total - kept.len());
        }
        if !kept.is_empty() || state == HistoryState::Complete {
            return Ok((kept, state));
        }
        before = last_read;
    }
}

/// Cuts the page (from newest to oldest) so that the frame fits
/// in `MAX_PAGE_BYTES`, keeping the most recent.
fn bounded(mut messages: Vec<ChatMessage>, state: HistoryState) -> SearchPage {
    let sizes: Vec<usize> = messages.iter().map(message_bytes).collect();
    let budget = MAX_PAGE_BYTES.saturating_sub(search_envelope_bytes());
    let kept = fit(&sizes, budget, Keep::First);
    let state = if kept.end < messages.len() {
        HistoryState::More
    } else {
        state
    };
    messages.truncate(kept.end);
    SearchPage { messages, state }
}

#[cfg(test)]
mod tests;

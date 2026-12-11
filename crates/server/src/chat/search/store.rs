//! Search on the storage, to be run in one go on the database
//! thread: what the requester can search comes from `rights` and is
//! applied by the storage before the page limit; each result
//! is re-checked by the pure rule (`Query::matches`).

use disvoice_protocol::{
    ChannelId, ChatMessage, HistoryState, MAX_PAGE_BYTES, MessageId, SEARCH_PAGE_SIZE, SearchQuery,
    SearchScope,
};
use disvoice_text::Query;

use crate::chat::page::{Keep, fit, message_bytes, search_envelope_bytes};
use crate::chat::rules::page;
use crate::chat::searchable_text;
use crate::chat::store::ChatError;
use crate::rights::{self, ChannelPolicy, Searchable, Viewer};
use crate::server_info::{Layout, LayoutStore};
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
/// `viewer` (F221 to F223): at most 25, bounded in bytes, each with the
/// quoted-message variant chosen for them (F213). The rights are re-read
/// at each page. A search without a usable word returns an empty page.
pub(crate) fn search<S>(
    store: &S,
    viewer: Viewer,
    scope: SearchScope,
    query: &SearchQuery,
    before: Option<MessageId>,
) -> Result<SearchPage, ChatError>
where
    S: LayoutStore + SearchReader,
{
    let layout = store.layout()?;
    let within = searchable(viewer, &layout, scope)?;
    let query = Query::new(query.as_str());
    if query.is_empty() || within.is_empty() {
        return Ok(SearchPage::empty());
    }
    let (rows, state) = checked_page(store, &query, &within, before)?;
    let messages = rows
        .into_iter()
        .filter_map(|message| {
            let policy = policy_of(&layout, message.channel_id)?;
            Some(rights::message_for(viewer, policy, message))
        })
        .collect();
    Ok(bounded(messages, state))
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

/// What `viewer` can search in `scope`. An unknown targeted channel is
/// not found; its rights are those of the history.
fn searchable(
    viewer: Viewer,
    layout: &Layout,
    scope: SearchScope,
) -> Result<Searchable, ChatError> {
    match scope {
        SearchScope::Channel { channel_id } => {
            let policy = policy_of(layout, channel_id).ok_or(ChatError::NotFound)?;
            Ok(rights::search_in_channel(viewer, channel_id, policy)?)
        }
        SearchScope::Server => Ok(rights::search_on_server(viewer, &layout.channels)),
    }
}

/// Policy of a channel of the layout; `None` if it does not exist.
fn policy_of(layout: &Layout, channel_id: ChannelId) -> Option<ChannelPolicy> {
    layout
        .channels
        .iter()
        .find(|channel| channel.id == channel_id)
        .map(ChannelPolicy::of)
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

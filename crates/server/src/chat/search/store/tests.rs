//! Re-check of the index rows: an index that returns rows that
//! the pure rule refuses distorts neither the state nor the following pages.

use disvoice_protocol::{
    ChannelId, ChatMessage, HistoryState, MentionSet, MessageBody, MessageId, Nickname, PinState,
    RoleId, SEARCH_PAGE_SIZE, Timestamp, UserId,
};
use disvoice_text::Query;

use super::{SearchReader, checked_page};
use crate::rights::{HistoryFloor, Searchable};
use crate::storage::StoreError;

/// Test index: returns its rows without looking at the query, like an
/// index that would diverge from the pure rule.
struct LooseIndex {
    /// From newest to oldest.
    rows: Vec<ChatMessage>,
}

impl SearchReader for LooseIndex {
    fn search_messages(
        &self,
        _query: &Query,
        _within: &Searchable,
        before: Option<MessageId>,
        limit: usize,
    ) -> Result<Vec<ChatMessage>, StoreError> {
        Ok(self
            .rows
            .iter()
            .filter(|message| before.is_none_or(|before| message.id < before))
            .take(limit)
            .cloned()
            .collect())
    }
}

fn message(id: u64, body: &str) -> ChatMessage {
    ChatMessage {
        id: MessageId::new(id).unwrap(),
        channel_id: ChannelId::new(1).unwrap(),
        author_id: UserId::new(1).unwrap(),
        author_role: RoleId::new(4).unwrap(),
        author_nickname: Nickname::new("alice").unwrap(),
        author_avatar: None,
        content: disvoice_protocol::MessageContent::text(MessageBody::new(body).unwrap()),
        created_at: Timestamp(0),
        edited_at: None,
        mentions: MentionSet::none(),
        reply: None,
        pin: PinState::Unpinned,
        link_preview: None,
    }
}

/// `count` rows of decreasing identifiers; those of `refused` do not
/// contain the searched word.
fn index(count: u64, refused: &[u64]) -> LooseIndex {
    let rows = (1..=count)
        .rev()
        .map(|id| {
            message(
                id,
                if refused.contains(&id) {
                    "autre"
                } else {
                    "chat"
                },
            )
        })
        .collect();
    LooseIndex { rows }
}

fn everything() -> Searchable {
    Searchable {
        full: vec![ChannelId::new(1).unwrap()],
        since_join: Vec::new(),
        floor: HistoryFloor::default(),
    }
}

/// All pages, following `before` = last returned result.
fn all_pages(store: &LooseIndex) -> Vec<(Vec<u64>, HistoryState)> {
    let (query, within) = (Query::new("chat"), everything());
    let (mut pages, mut before) = (Vec::new(), None);
    loop {
        let (rows, state) = checked_page(store, &query, &within, before).unwrap();
        before = rows.last().map(|message| message.id);
        pages.push((rows.iter().map(|m| m.id.get()).collect(), state));
        if state == HistoryState::Complete {
            return pages;
        }
    }
}

#[test]
fn a_refused_row_keeps_the_page_open() {
    let size = SEARCH_PAGE_SIZE as u64;
    // 26 rows returned, one of them refused: the page must stay `more`.
    let store = index(size + 1, &[size]);
    let (rows, state) = checked_page(&store, &Query::new("chat"), &everything(), None).unwrap();
    assert_eq!(state, HistoryState::More);
    assert_eq!(rows.len(), SEARCH_PAGE_SIZE - 1);
    assert!(
        rows.iter()
            .all(|m| m.content.as_text().unwrap().body_text() == "chat")
    );
}

#[test]
fn refused_rows_skip_nothing_and_repeat_nothing() {
    let size = SEARCH_PAGE_SIZE as u64;
    // Refusal at the end of a page, then an entire refused page.
    let mut refused = vec![size * 3 - 1, size * 3];
    refused.extend(size + 1..=size * 2 + 1);
    let store = index(size * 3, &refused);
    let pages = all_pages(&store);
    let found: Vec<u64> = pages.iter().flat_map(|(ids, _)| ids.clone()).collect();
    let expected: Vec<u64> = (1..=size * 3)
        .rev()
        .filter(|id| !refused.contains(id))
        .collect();
    assert_eq!(found, expected);
    assert!(pages.iter().all(|(ids, _)| !ids.is_empty()));
}

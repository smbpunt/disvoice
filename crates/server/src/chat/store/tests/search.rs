//! Search (F221 to F224) on both storages: rights applied before
//! the limit (no hollow page), floor, pages, size in bytes,
//! edited or deleted message, search without a word. The same cases against a
//! real server: `tests/search*.rs`.

use disvoice_protocol::{
    ErrorCode, MAX_MESSAGE_CHARS, MAX_PAGE_BYTES, SEARCH_PAGE_SIZE, SearchQuery, SearchScope,
    ServerMessage,
};

use super::*;
use crate::chat::search::store::{SearchPage, search};
use crate::chat::{SearchReader, store};
use crate::server_info::LayoutStore;

trait Searching: Setup + SearchReader + LayoutStore {}
impl<S: Setup + SearchReader + LayoutStore> Searching for S {}

fn find<S: Searching>(
    store: &S,
    viewer: Viewer,
    scope: SearchScope,
    text: &str,
    before: Option<MessageId>,
) -> Result<SearchPage, ChatError> {
    search(
        store,
        reading(viewer),
        scope,
        &SearchQuery::new(text).unwrap(),
        before,
    )
}

fn on_server<S: Searching>(store: &S, viewer: Viewer, text: &str) -> SearchPage {
    find(store, viewer, SearchScope::Server, text, None).unwrap()
}

fn ids(page: &SearchPage) -> Vec<MessageId> {
    page.messages.iter().map(|message| message.id).collect()
}

fn newest_first(sent: &[MessageId]) -> Vec<MessageId> {
    sent.iter().rev().copied().collect()
}

/// F223: 30 recent results in a reserved channel do not hollow out the
/// page of a member: they receive their 25 readable, older results.
fn rights_apply_before_the_limit<S: Searching>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let (full, admins) = (HistoryMode::Full, ChannelAudience::Admins);
    let secret = create_channel(&mut store, "secret", full, admins);
    let readable: Vec<MessageId> = (0..SEARCH_PAGE_SIZE)
        .map(|i| post(&mut store, member(alice), channel, &format!("chat {i}")).id)
        .collect();
    for i in 0..30 {
        post(&mut store, admin(bob), secret, &format!("chat secret {i}"));
    }
    let page = on_server(&store, member(alice).viewer, "chat");
    assert_eq!(ids(&page), newest_first(&readable));
    assert_eq!(page.state, HistoryState::Complete);
    let page = on_server(&store, admin(bob).viewer, "chat");
    assert!(page.messages.iter().all(|m| m.channel_id == secret));
    assert_eq!(page.state, HistoryState::More);
    let scope = channel_scope(secret);
    let refused = find(&store, member(alice).viewer, scope, "chat", None).map_err(ErrorCode::from);
    assert_eq!(refused, Err(ErrorCode::NotFound));
}

fn channel_scope(channel_id: ChannelId) -> SearchScope {
    SearchScope::Channel { channel_id }
}

/// F54, F223: under the floor, a "since arrival" message is not
/// returned; in a full channel, it is.
fn the_floor_hides_old_messages<S: Searching>(mut store: S) {
    let (alice, _, since_join, _) = prepare(&mut store);
    let full = create_channel(
        &mut store,
        "complet",
        HistoryMode::Full,
        ChannelAudience::Everyone,
    );
    let hidden = post(&mut store, member(alice), since_join, "vieux café").id;
    let kept = post(&mut store, member(alice), full, "vieux café").id;
    let carol = create_user(&mut store, 3, "carol");
    let fresh = post(&mut store, member(alice), since_join, "café neuf").id;
    let reader = viewer(Powers::member(), carol.history_floor);
    assert_eq!(ids(&on_server(&store, reader, "cafe")), [fresh, kept]);
    assert_eq!(
        ids(&on_server(&store, member(alice).viewer, "cafe")),
        [fresh, kept, hidden]
    );
    let page = find(&store, reader, channel_scope(since_join), "vieux", None).unwrap();
    assert!(page.messages.is_empty());
}

/// F222: pages of 25, the rest through `before`.
fn pages_go_backwards<S: Searching>(mut store: S) {
    let (alice, _, channel, other) = prepare(&mut store);
    let sent: Vec<MessageId> = (0..30)
        .map(|i| {
            let target = if i % 2 == 0 { channel } else { other };
            post(&mut store, member(alice), target, &format!("Réunion n°{i}")).id
        })
        .collect();
    let reader = member(alice).viewer;
    let first = on_server(&store, reader, "reu");
    assert_eq!(ids(&first), newest_first(&sent[5..]));
    assert_eq!(first.state, HistoryState::More);
    let oldest = first.messages.last().map(|m| m.id);
    let second = find(&store, reader, SearchScope::Server, "reu", oldest).unwrap();
    assert_eq!(ids(&second), newest_first(&sent[..5]));
    assert_eq!(second.state, HistoryState::Complete);
    let mine = find(&store, reader, channel_scope(other), "reu", None).unwrap();
    assert!(mine.messages.iter().all(|m| m.channel_id == other));
    assert_eq!(mine.messages.len(), 15);
}

/// `MAX_PAGE_BYTES`: 25 long results do not fit in a frame;
/// the page keeps the most recent and says that some remain.
fn pages_are_bounded_in_bytes<S: Searching>(mut store: S) {
    let (alice, _, channel, _) = prepare(&mut store);
    let long = format!("mot {}", "x".repeat(MAX_MESSAGE_CHARS - 4));
    let sent: Vec<MessageId> = (0..SEARCH_PAGE_SIZE)
        .map(|_| post(&mut store, member(alice), channel, &long).id)
        .collect();
    let page = on_server(&store, member(alice).viewer, "mot");
    assert!(page.messages.len() < SEARCH_PAGE_SIZE);
    assert_eq!(page.messages.first().map(|m| m.id), sent.last().copied());
    assert_eq!(page.state, HistoryState::More);
    let frame = ServerMessage::SearchResults {
        messages: page.messages,
        state: page.state,
    };
    assert!(serde_json::to_vec(&frame).unwrap().len() <= MAX_PAGE_BYTES);
}

/// F224: an edited message is found by its new text, no longer by
/// the old one; deleted, it is no longer returned.
fn edits_and_deletions_follow<S: Searching>(mut store: S) {
    let (alice, _, channel, _) = prepare(&mut store);
    let id = post(&mut store, member(alice), channel, "ancien texte").id;
    let body = MessageBody::new("nouveau texte").unwrap();
    edit(
        &mut store,
        member(alice),
        id,
        &MessageChange::text(body.clone()),
        Timestamp(2),
    )
    .unwrap();
    let reader = member(alice).viewer;
    assert!(on_server(&store, reader, "ancien").messages.is_empty());
    let found = on_server(&store, reader, "nouv");
    assert_eq!(
        found.messages[0].content.as_text().unwrap().body(),
        Some(&body)
    );
    assert_eq!(ids(&on_server(&store, reader, "texte")), [id]);
    store::delete(&mut store, member(alice), id).unwrap();
    assert!(on_server(&store, reader, "texte").messages.is_empty());
}

/// F221: without a word of two characters, empty and complete page; the targeted
/// channel is checked first.
fn a_query_without_words_finds_nothing<S: Searching>(mut store: S) {
    let (alice, _, channel, _) = prepare(&mut store);
    post(&mut store, member(alice), channel, "a b c 🎉 !");
    let page = on_server(&store, member(alice).viewer, "a b 🎉 !");
    assert_eq!(
        (page.messages.len(), page.state),
        (0, HistoryState::Complete)
    );
    let unknown = channel_scope(ChannelId::new(999).unwrap());
    let refused = find(&store, member(alice).viewer, unknown, "a", None);
    assert!(matches!(refused, Err(ChatError::NotFound)));
}

#[test]
fn rights_apply_before_the_limit_in_memory() {
    rights_apply_before_the_limit(MemoryStore::default());
}

#[test]
fn rights_apply_before_the_limit_in_sqlite() {
    rights_apply_before_the_limit(sqlite());
}

#[test]
fn the_floor_hides_old_messages_in_memory() {
    the_floor_hides_old_messages(MemoryStore::default());
}

#[test]
fn the_floor_hides_old_messages_in_sqlite() {
    the_floor_hides_old_messages(sqlite());
}

#[test]
fn pages_go_backwards_in_memory() {
    pages_go_backwards(MemoryStore::default());
}

#[test]
fn pages_go_backwards_in_sqlite() {
    pages_go_backwards(sqlite());
}

#[test]
fn pages_are_bounded_in_bytes_in_memory() {
    pages_are_bounded_in_bytes(MemoryStore::default());
}

#[test]
fn pages_are_bounded_in_bytes_in_sqlite() {
    pages_are_bounded_in_bytes(sqlite());
}

#[test]
fn edits_and_deletions_follow_in_memory() {
    edits_and_deletions_follow(MemoryStore::default());
}

#[test]
fn edits_and_deletions_follow_in_sqlite() {
    edits_and_deletions_follow(sqlite());
}

#[test]
fn a_query_without_words_finds_nothing_in_memory() {
    a_query_without_words_finds_nothing(MemoryStore::default());
}

#[test]
fn a_query_without_words_finds_nothing_in_sqlite() {
    a_query_without_words_finds_nothing(sqlite());
}

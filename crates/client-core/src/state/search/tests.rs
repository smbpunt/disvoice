//! Search results and requests in flight (F222, F224), without
//! network.

use disvoice_protocol::{
    ChannelId, ChatMessage, HistoryState, MentionSet, MessageBody, MessageId, Nickname, PinState,
    Timestamp, UserId,
};
use disvoice_text::Query;

use super::{SearchList, SearchRequest, SearchRequests};
use crate::servers::ServerId;

const MORE: HistoryState = HistoryState::More;
const DONE: HistoryState = HistoryState::Complete;

fn id(id: u64) -> MessageId {
    MessageId::new(id).expect("message")
}

fn message(number: u64, body: &str) -> ChatMessage {
    ChatMessage {
        id: id(number),
        channel_id: ChannelId::new(1).expect("canal"),
        author_id: UserId::new(2).expect("auteur"),
        author_role: disvoice_protocol::RoleId::new(2).unwrap(),
        author_nickname: Nickname::new("bob").expect("pseudo"),
        author_avatar: None,
        content: disvoice_protocol::MessageContent::text(MessageBody::new(body).expect("texte")),
        created_at: Timestamp(1_795_784_709_000),
        edited_at: None,
        mentions: MentionSet::none(),
        pin: PinState::Unpinned,
        reply: None,
        link_preview: None,
    }
}

/// Results `ids`, from newest to oldest as in
/// `search_results`.
fn found(ids: &[u64]) -> Vec<ChatMessage> {
    ids.iter()
        .map(|number| message(*number, &format!("été {number}")))
        .collect()
}

fn listed(list: &SearchList) -> Vec<u64> {
    list.messages().map(|message| message.id.get()).collect()
}

fn request(server: u32, search: u64, ticket: u64) -> SearchRequest {
    SearchRequest {
        server: ServerId(server),
        search,
        ticket,
        cursor: None,
    }
}

/// F222: the first page fills the list; the next one starts from the
/// oldest result received and adds only older results, without
/// duplicates.
#[test]
fn pages_follow_the_oldest_result_without_duplicates() {
    let mut list = SearchList::default();
    assert!(!list.loaded());
    assert_eq!(list.next_page(), None);
    list.page(None, &found(&[90, 70, 50]), MORE);
    assert_eq!(listed(&list), [90, 70, 50]);
    assert_eq!(list.next_page(), Some(id(50)));
    // A page that would repeat a result already there does not make it a duplicate.
    list.page(Some(id(50)), &found(&[50, 40, 30]), DONE);
    assert_eq!(listed(&list), [90, 70, 50, 40, 30]);
    assert_eq!(list.next_page(), None);
}

/// The bound of the next page stays the oldest result received, even
/// if it was removed since.
#[test]
fn the_cursor_survives_a_removed_result() {
    let mut list = SearchList::default();
    list.page(None, &found(&[90, 50]), MORE);
    list.removed(id(50));
    assert_eq!(listed(&list), [90]);
    assert_eq!(list.next_page(), Some(id(50)));
    list.removed(id(90));
    assert_eq!(list.next_page(), Some(id(50)));
}

/// An empty, complete first page: no result, nothing to load.
#[test]
fn an_empty_first_page_is_complete() {
    let mut list = SearchList::default();
    list.page(None, &[], DONE);
    assert!(list.loaded());
    assert_eq!(listed(&list), Vec::<u64>::new());
    assert_eq!(list.next_page(), None);
}

/// A later page without a first page is not shown; a new
/// first page replaces everything.
#[test]
fn a_first_page_replaces_everything() {
    let mut list = SearchList::default();
    list.page(Some(id(50)), &found(&[40]), DONE);
    assert!(!list.loaded());
    list.page(None, &found(&[90, 80]), MORE);
    list.page(None, &found(&[60]), DONE);
    assert_eq!(listed(&list), [60]);
    assert_eq!(list.next_page(), None);
}

/// F224: an edited result that still matches shows its new
/// text, otherwise it leaves; a message that is not a result does not
/// enter.
#[test]
fn an_edited_result_stays_only_if_it_still_matches() {
    let query = Query::new("ete");
    let mut list = SearchList::default();
    list.page(None, &found(&[90, 70]), DONE);
    list.edited(&message(90, "Un ÉTÉ chaud"), &query);
    let body = list
        .messages()
        .next()
        .map(|m| m.content.as_text().unwrap().body_text().to_owned());
    assert_eq!(body.as_deref(), Some("Un ÉTÉ chaud"));
    list.edited(&message(70, "hiver"), &query);
    assert_eq!(listed(&list), [90]);
    list.edited(&message(10, "été"), &query);
    assert_eq!(listed(&list), [90]);
}

/// A single request in flight: the next one waits, a more recent one
/// replaces it, and goes out when the first has its page.
#[test]
fn one_request_at_a_time() {
    let mut requests = SearchRequests::default();
    assert_eq!(requests.submit(request(1, 1, 1)), Some(request(1, 1, 1)));
    assert_eq!(requests.submit(request(1, 2, 2)), None);
    assert_eq!(requests.submit(request(1, 3, 3)), None);
    assert_eq!(requests.next(), None);
    // The late page is attached to the first request.
    assert_eq!(requests.answered(ServerId(1)), Some(request(1, 1, 1)));
    assert_eq!(requests.next(), Some(request(1, 3, 3)));
    assert_eq!(requests.answered(ServerId(2)), None);
    assert_eq!(requests.answered(ServerId(1)), Some(request(1, 3, 3)));
    assert_eq!(requests.answered(ServerId(1)), None);
}

/// A refusal ends its request, and only it; a cut forgets the
/// requests of its connection; a closed search no longer sends its own.
#[test]
fn refusals_and_losses_end_their_requests() {
    let mut requests = SearchRequests::default();
    requests.submit(request(1, 1, 1));
    requests.submit(request(1, 2, 2));
    assert_eq!(requests.refused(2), None);
    assert_eq!(requests.refused(1), Some(request(1, 1, 1)));
    assert_eq!(requests.next(), Some(request(1, 2, 2)));
    requests.submit(request(1, 3, 3));
    assert_eq!(requests.lost(ServerId(2)), None);
    assert_eq!(requests.lost(ServerId(1)), Some(request(1, 2, 2)));
    assert_eq!(requests.next(), None);
    requests.submit(request(1, 4, 4));
    requests.submit(request(1, 5, 5));
    requests.drop_queued();
    assert_eq!(requests.answered(ServerId(1)), Some(request(1, 4, 4)));
    assert_eq!(requests.next(), None);
}

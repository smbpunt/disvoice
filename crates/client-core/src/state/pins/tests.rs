//! Pinned list and requests in progress (F218), without network.

use disvoice_protocol::{
    ChannelId, ChatMessage, HistoryState, MentionSet, MessageBody, MessageId, Nickname, PinState,
    Timestamp, UserId,
};

use super::{PinAnswer, PinList, PinRefusal, PinRequests, Pinned};

const MORE: HistoryState = HistoryState::More;
const DONE: HistoryState = HistoryState::Complete;

fn id(id: u64) -> MessageId {
    MessageId::new(id).expect("message")
}

fn channel(id: u64) -> ChannelId {
    ChannelId::new(id).expect("canal")
}

fn message(number: u64, body: &str, pin: PinState) -> ChatMessage {
    ChatMessage {
        id: id(number),
        channel_id: channel(1),
        author_id: UserId::new(2).expect("auteur"),
        author_role: disvoice_protocol::RoleId::new(2).unwrap(),
        author_nickname: Nickname::new("bob").expect("pseudo"),
        author_avatar: None,
        content: disvoice_protocol::MessageContent::text(MessageBody::new(body).expect("texte")),
        created_at: Timestamp(1_795_784_709_000),
        edited_at: None,
        mentions: MentionSet::none(),
        pin,
        reply: None,
        link_preview: None,
    }
}

/// Pinned messages `ids`, from newest to oldest as in `pins`.
fn pinned(ids: &[u64]) -> Vec<ChatMessage> {
    ids.iter()
        .map(|number| message(*number, &format!("épinglé {number}"), PinState::Pinned))
        .collect()
}

fn ids(list: &PinList) -> Vec<u64> {
    list.messages().map(|message| message.id.get()).collect()
}

/// F218: the first page replaces the list, from newest to
/// oldest; the next one adds the oldest, then nothing more to
/// request.
#[test]
fn pages_fill_the_list_newest_first() {
    let mut list = PinList::default();
    assert!(!list.loaded());
    assert_eq!(list.next_page(), None);
    list.page(None, &pinned(&[40, 30]), MORE);
    assert_eq!(ids(&list), [40, 30]);
    assert_eq!(list.next_page(), Some(id(30)));
    list.page(Some(id(30)), &pinned(&[20, 10]), DONE);
    assert_eq!(ids(&list), [40, 30, 20, 10]);
    assert_eq!(list.next_page(), None);
    // Requested again, the first page replaces everything.
    list.page(None, &pinned(&[40]), DONE);
    assert_eq!(ids(&list), [40]);
}

/// A later page for a list with no first page is ignored, and
/// it takes only what precedes its cursor.
#[test]
fn a_following_page_only_extends_a_loaded_list() {
    let mut list = PinList::default();
    list.page(Some(id(30)), &pinned(&[20]), DONE);
    assert!(!list.loaded() && ids(&list).is_empty());
    list.page(None, &pinned(&[40, 30]), MORE);
    list.page(Some(id(30)), &pinned(&[35, 20]), DONE);
    assert_eq!(ids(&list), [40, 30, 20]);
}

/// F218: a pinned message loaded in the thread enters right away; unknown, the
/// list must be requested again; older than the loaded ones when any
/// remain, or before the first page, an upcoming page will contain it.
#[test]
fn a_pinned_message_enters_the_list() {
    let mut list = PinList::default();
    assert_eq!(list.pinned(id(5), None), Pinned::Nothing);
    list.page(None, &pinned(&[40, 30]), MORE);
    let loaded = message(50, "nouveau", PinState::Unpinned);
    assert_eq!(list.pinned(id(50), Some(&loaded)), Pinned::Nothing);
    assert_eq!(ids(&list), [50, 40, 30]);
    assert_eq!(
        list.messages().next().map(|first| first.pin),
        Some(PinState::Pinned)
    );
    assert_eq!(list.pinned(id(35), None), Pinned::Reload);
    assert_eq!(list.pinned(id(20), None), Pinned::Nothing);
    assert_eq!(list.pinned(id(40), None), Pinned::Nothing);
}

/// F219: unpinned or deleted, it leaves the list; edited, its text
/// follows; edited while said to be unpinned, it leaves.
#[test]
fn the_list_follows_unpins_deletions_and_edits() {
    let mut list = PinList::default();
    list.page(None, &pinned(&[40, 30, 20]), DONE);
    list.removed(id(30));
    assert_eq!(ids(&list), [40, 20]);
    list.edited(&message(40, "corrigé", PinState::Pinned));
    assert_eq!(
        list.messages()
            .next()
            .map(|first| first.content.as_text().unwrap().body_text()),
        Some("corrigé")
    );
    list.edited(&message(99, "inconnu", PinState::Pinned));
    assert_eq!(ids(&list), [40, 20]);
    list.edited(&message(20, "plus épinglé", PinState::Unpinned));
    assert_eq!(ids(&list), [40]);
}

/// A page answers the oldest request in progress for its channel;
/// a refused request no longer waits for one; a page that nothing awaits
/// is attached to nothing.
#[test]
fn pages_answer_requests_in_order() {
    let mut requests = PinRequests::default();
    assert_eq!(requests.answered(channel(1), None), PinAnswer::Unexpected);
    requests.sent(channel(1), None);
    requests.sent(channel(2), None);
    requests.sent(channel(1), Some(id(30)));
    assert!(requests.waiting(channel(2)));
    assert_eq!(
        requests.answered(channel(1), Some(id(40))),
        PinAnswer::Page(None)
    );
    assert_eq!(requests.refused(channel(2), None), PinRefusal::Known);
    assert!(!requests.waiting(channel(2)));
    assert_eq!(
        requests.answered(channel(1), Some(id(20))),
        PinAnswer::Page(Some(id(30)))
    );
    assert!(!requests.waiting(channel(1)));
    // A request from another channel, in front, whose refusal has not
    // arrived yet, is forgotten.
    requests.sent(channel(2), None);
    requests.sent(channel(1), None);
    assert_eq!(requests.answered(channel(1), None), PinAnswer::Page(None));
    assert!(!requests.waiting(channel(2)));
}

/// A re-request of the first page makes the channel's previous requests
/// obsolete: their pages are ignored.
#[test]
fn a_new_first_page_makes_older_requests_stale() {
    let mut requests = PinRequests::default();
    requests.sent(channel(1), Some(id(30)));
    requests.sent(channel(1), None);
    assert_eq!(
        requests.answered(channel(1), Some(id(20))),
        PinAnswer::Stale
    );
    assert_eq!(
        requests.answered(channel(1), Some(id(40))),
        PinAnswer::Page(None)
    );
    assert!(!requests.waiting(channel(1)));
}

/// Refusal arrived after the next page: a page that cannot follow
/// the cursor makes its request be held as refused, and the refusal, arriving
/// afterwards, finds it; a page that could have followed it is attached
/// to it, and the refusal then says it was misread. In both
/// cases, nothing is awaited any more.
#[test]
fn a_late_refusal_never_leaves_a_request_waiting() {
    let mut requests = PinRequests::default();
    requests.sent(channel(1), Some(id(30)));
    requests.sent(channel(1), None);
    assert_eq!(
        requests.answered(channel(1), Some(id(40))),
        PinAnswer::Page(None)
    );
    assert_eq!(
        requests.refused(channel(1), Some(id(30))),
        PinRefusal::Known
    );
    assert!(!requests.waiting(channel(1)));
    requests.sent(channel(1), Some(id(30)));
    requests.sent(channel(1), None);
    assert_eq!(
        requests.answered(channel(1), Some(id(15))),
        PinAnswer::Stale
    );
    assert_eq!(
        requests.refused(channel(1), Some(id(30))),
        PinRefusal::Misread
    );
    assert!(!requests.waiting(channel(1)));
}

/// All loaded ones gone while some remain: the list must be
/// requested again; when none remain, it is empty.
#[test]
fn an_emptied_list_with_older_pins_is_exhausted() {
    let mut list = PinList::default();
    list.page(None, &pinned(&[40, 30]), MORE);
    list.removed(id(40));
    assert!(!list.exhausted());
    list.removed(id(30));
    assert!(list.exhausted());
    list.page(None, &pinned(&[]), DONE);
    assert!(!list.exhausted());
}

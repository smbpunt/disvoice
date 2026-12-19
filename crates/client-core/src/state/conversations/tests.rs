use disvoice_protocol::{AvatarId, ChannelId, HistoryState, Nickname, Timestamp, UserId};

use super::fixtures::{direct, group, participant, said};
use super::*;
use disvoice_protocol::Participant;

const ME: u64 = 1;

fn place(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

fn with(other: u64, nickname: &str) -> (Participant, Participant) {
    (participant(ME, "alice"), participant(other, nickname))
}

fn order(list: &Conversations) -> Vec<u64> {
    list.list().iter().map(|known| known.id().get()).collect()
}

/// F323: the list is sorted by last activity, newest first, and a
/// message received moves its conversation to the top.
#[test]
fn a_received_message_moves_its_conversation_first() {
    let mut list = Conversations::default();
    list.entered(&direct(10, with(2, "bob"), 3_000, (None, 0)));
    list.entered(&direct(11, with(3, "carl"), 2_000, (None, 0)));
    assert_eq!(order(&list), [10, 11]);
    let message = said(50, 11, (3, "carl"), 4_000);
    list.message_created(&message);
    assert_eq!(order(&list), [11, 10]);
    let last = list
        .get(place(11))
        .and_then(ListedConversation::last_message);
    assert_eq!(last, Some(&message));
}

/// F322, F324: a conversation met again is known, its unread stay the
/// live ones; a page read before a live message never moves it back.
#[test]
fn a_page_read_late_never_moves_a_conversation_back() {
    let mut list = Conversations::default();
    let first = direct(10, with(2, "bob"), 3_000, (None, 0));
    assert_eq!(list.entered(&first), Entered::New(place(10)));
    list.message_created(&said(50, 10, (2, "bob"), 5_000));
    assert_eq!(list.entered(&first), Entered::Known);
    let last = list
        .get(place(10))
        .and_then(ListedConversation::last_message);
    assert_eq!(last.map(|last| last.id.get()), Some(50));
    assert_eq!(
        list.get(place(10)).map(|known| known.rank().0),
        Some(Timestamp(5_000))
    );
}

/// F318: a group is listed and known like a direct message, until it is
/// closed.
#[test]
fn a_group_is_listed() {
    let mut list = Conversations::default();
    assert_eq!(
        list.entered(&group(20, participant(ME, "alice"))),
        Entered::New(place(20))
    );
    assert_eq!(order(&list), [20]);
    assert!(list.knows(place(20)));
    list.closed(place(20));
    assert!(!list.knows(place(20)));
}

/// F324: an announced conversation waits for its page while the server
/// has more, and stops waiting once listed.
#[test]
fn announced_conversations_wait_for_their_page() {
    let mut list = Conversations::announced([place(12)]);
    assert!(list.holds(place(12)));
    assert!(!list.awaits_announced(), "no page read yet");
    let page = [direct(10, with(2, "bob"), 3_000, (None, 0))];
    list.entered(&page[0]);
    list.paged(HistoryState::More, &page);
    assert!(list.awaits_announced());
    list.entered(&direct(12, with(3, "carl"), 1_000, (None, 2)));
    assert!(!list.awaits_announced());
    assert_eq!(list.pages(), Some(HistoryState::More));
}

/// F333: a new nickname or picture is seen in the list and in the last
/// message.
#[test]
fn a_rename_and_a_picture_follow_the_participants() {
    let mut list = Conversations::default();
    let last = said(50, 10, (2, "bob"), 3_000);
    list.entered(&direct(10, with(2, "bob"), 3_000, (Some(last), 1)));
    let bob = UserId::new(2).unwrap();
    list.renamed(bob, &Nickname::new("robert").unwrap());
    let avatar = AvatarId::new("a1").unwrap();
    list.pictured(bob, Some(&avatar));
    let known = list.get(place(10)).unwrap();
    let other = known.others(UserId::new(ME).unwrap()).next().unwrap();
    assert_eq!(other.nickname.as_str(), "robert");
    assert_eq!(other.avatar, Some(avatar));
    assert_eq!(
        known.last_message().unwrap().author_nickname.as_str(),
        "robert"
    );
}

/// F325: hidden, the conversation leaves the list.
#[test]
fn a_closed_conversation_leaves_the_list() {
    let mut list = Conversations::default();
    list.entered(&direct(10, with(2, "bob"), 3_000, (None, 0)));
    list.closed(place(10));
    assert!(list.get(place(10)).is_none());
    assert!(!list.holds(place(10)));
}

/// F323: the next page starts after the oldest conversation received,
/// a group included, never at the oldest one listed.
#[test]
fn the_next_page_starts_after_the_oldest_received_group_included() {
    let mut list = Conversations::default();
    assert_eq!(list.cursor(), None);
    let first = [
        direct(10, with(2, "bob"), 3_000, (None, 0)),
        group(20, participant(ME, "alice")),
    ];
    list.paged(HistoryState::More, &first);
    let group_at = first[1].parts().activity_at;
    assert_eq!(
        list.cursor().map(|cursor| cursor.channel_id),
        Some(place(20))
    );
    // A page 1 read again never takes the bound back.
    list.paged(HistoryState::More, &first[..1]);
    assert_eq!(
        list.cursor().map(|cursor| cursor.activity_at),
        Some(group_at)
    );
}

/// A page answered before a conversation left my list does not bring it
/// back; the conversation opened again does come back.
#[test]
fn a_late_page_never_brings_back_a_closed_conversation() {
    let mut list = Conversations::default();
    let bob = direct(10, with(2, "bob"), 3_000, (None, 0));
    list.entered(&bob);
    list.closed(place(10));
    assert!(!list.page_brings(&bob));
    list.entered(&bob);
    assert!(list.page_brings(&bob));
    assert!(list.get(place(10)).is_some());
}

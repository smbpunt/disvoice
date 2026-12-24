//! Tests of the list of views.

use super::*;

const ALICE: u64 = 4;
const BOB: u64 = 5;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

/// Number, then sharer and `mark` of each view, of the list that leaves now.
fn sent(list: &mut ViewList) -> Option<(ListNumber, Vec<(u64, u8)>)> {
    let (number, message) = list.next()?;
    let ClientMessage::Video(VideoRequest::SetVideoViews { views }) = message else {
        panic!("list of views expected: {message:?}");
    };
    let views = views.as_slice().iter();
    let views = views.map(|view| (view.user_id.get(), view.mark.0));
    Some((number, views.collect()))
}

/// F120: one watches a single share, in full version and with its sound, on
/// the first slot; or nothing.
#[test]
fn a_watched_share_is_one_full_view_on_the_first_slot() {
    let mut list = ViewList::default();
    assert_eq!(list.next(), None, "nothing to say");
    list.watch(Some(user(ALICE)));
    let (number, message) = list.next().unwrap();
    assert_eq!(
        serde_json::to_value(message).unwrap(),
        serde_json::json!({"type": "set_video_views", "views": [
            {"slot": 0, "mark": 1, "user_id": 4, "kind": "share", "version": "full",
             "audio": "on"}
        ]})
    );
    list.accepted(number);
    list.watch(None);
    let (_, message) = list.next().unwrap();
    assert_eq!(
        serde_json::to_value(message).unwrap(),
        serde_json::json!({"type": "set_video_views", "views": []})
    );
}

/// Protocol 12, rules of use: one request in flight, the last list wins.
#[test]
fn one_list_flies_at_a_time_and_the_last_one_wins() {
    let mut list = ViewList::default();
    list.watch(Some(user(ALICE)));
    let (first, views) = sent(&mut list).unwrap();
    assert_eq!(views, [(ALICE, 1)]);
    // Two clicks during the wait: only the last one leaves, with the answer.
    list.watch(Some(user(BOB)));
    list.watch(None);
    list.watch(Some(user(BOB)));
    assert_eq!(sent(&mut list), None);
    assert!(list.accepted(first) && !list.is_served());
    let (second, views) = sent(&mut list).unwrap();
    assert_eq!(views, [(BOB, 3)]);
    // An answer already given says nothing any more.
    assert!(!list.accepted(first) && !list.refused(first));
    assert_eq!(sent(&mut list), None, "still in flight");
    assert!(list.accepted(second) && list.is_served());
    assert_eq!(list.served(), Some(user(BOB)));
    assert_eq!(sent(&mut list), None);
}

/// A new number each time the slot changes video, back and forth included;
/// the same one when the same list is sent again.
#[test]
fn each_change_of_video_has_a_new_mark_and_a_repeat_keeps_it() {
    let mut list = ViewList::default();
    let mut ask = |sharer: Option<u64>| {
        list.watch(sharer.map(user));
        list.send_again();
        let (number, views) = sent(&mut list)?;
        list.accepted(number);
        Some(views)
    };
    assert_eq!(ask(None), None, "nothing watched: nothing to repeat");
    assert_eq!(ask(Some(ALICE)), Some(vec![(ALICE, 1)]));
    assert_eq!(ask(Some(ALICE)), Some(vec![(ALICE, 1)]));
    assert_eq!(ask(Some(BOB)), Some(vec![(BOB, 2)]));
    assert_eq!(ask(None), Some(vec![]));
    assert_eq!(ask(None), None);
    assert_eq!(ask(Some(BOB)), Some(vec![(BOB, 3)]));
}

/// Refused, the server keeps the previous list: it is taken back as it was,
/// without sending it again.
#[test]
fn a_refused_list_leaves_the_previous_one() {
    let mut list = ViewList::default();
    list.watch(Some(user(ALICE)));
    let (number, _) = sent(&mut list).unwrap();
    list.accepted(number);
    list.watch(Some(user(BOB)));
    let (number, _) = sent(&mut list).unwrap();
    assert!(list.refused(number));
    assert_eq!(list.served(), Some(user(ALICE)));
    list.resume();
    assert_eq!(sent(&mut list), None);
    list.send_again();
    assert_eq!(sent(&mut list).unwrap().1, [(ALICE, 1)]);
}

/// Voice lost with a request in flight: the empty list follows it at once,
/// their late answers say nothing, and the numbers go on.
#[test]
fn what_is_withdrawn_does_not_come_back() {
    let mut list = ViewList::default();
    assert_eq!(list.withdraw(), None, "nothing was asked for");
    list.watch(Some(user(ALICE)));
    let (late, _) = sent(&mut list).unwrap();
    let (withdrawn, message) = list.withdraw().expect("empty list");
    let views = VideoViews::default();
    assert_eq!(
        message,
        ClientMessage::Video(VideoRequest::SetVideoViews { views })
    );
    assert_eq!(sent(&mut list), None);
    list.watch(Some(user(ALICE)));
    let (number, views) = sent(&mut list).unwrap();
    assert_eq!(views, [(ALICE, 2)]);
    assert!(!list.accepted(late) && !list.accepted(withdrawn));
    assert_eq!(list.served(), None);
    assert!(list.accepted(number));
}

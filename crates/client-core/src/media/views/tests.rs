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

/// Sharers of the list the server last accepted.
fn served(list: &ViewList) -> Vec<u64> {
    let views = list.served().as_slice().iter();
    views.map(|view| view.user_id.get()).collect()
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
    assert!(list.accepted(first) && list.is_due());
    let (second, views) = sent(&mut list).unwrap();
    assert_eq!(views, [(BOB, 3)]);
    // An answer already given says nothing any more.
    assert!(!list.accepted(first) && !list.refused(first));
    assert_eq!(sent(&mut list), None, "still in flight");
    assert!(list.accepted(second) && !list.is_due());
    assert_eq!(served(&list), [BOB]);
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

/// Refused, the server keeps the previous list, and the refused one does not
/// leave again as it is; the previous one taken back leaves once, in case the
/// answer was only lost.
#[test]
fn a_refused_list_leaves_the_previous_one() {
    let mut list = ViewList::default();
    list.watch(Some(user(ALICE)));
    let (number, _) = sent(&mut list).unwrap();
    list.accepted(number);
    list.watch(Some(user(BOB)));
    let (number, _) = sent(&mut list).unwrap();
    assert!(list.refused(number));
    assert_eq!(served(&list), [ALICE]);
    assert_eq!(sent(&mut list), None);
    list.watch(Some(user(ALICE)));
    let (number, views) = sent(&mut list).unwrap();
    assert_eq!(views, [(ALICE, 3)]);
    assert!(list.accepted(number));
    assert_eq!(sent(&mut list), None);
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
    assert_eq!(served(&list), [0; 0]);
    assert!(list.accepted(number));
}

fn wanted(id: u64, kind: VideoKind, version: ViewVersion, audio: ViewAudio) -> WantedVideo {
    WantedVideo {
        video: VideoId {
            user: user(id),
            kind,
        },
        version,
        audio,
    }
}

fn share(id: u64) -> WantedVideo {
    wanted(id, VideoKind::Share, ViewVersion::Full, ViewAudio::On)
}

fn webcam(id: u64) -> WantedVideo {
    wanted(id, VideoKind::Webcam, ViewVersion::Light, ViewAudio::Off)
}

/// Slot, sender and `mark` of each view wanted.
fn places(list: &ViewList) -> Vec<(u64, u64, u8)> {
    let views = list.wanted().as_slice().iter();
    views
        .map(|view| (view.slot.get(), view.user_id.get(), view.mark.0))
        .collect()
}

/// F461: the shares go to the slots with sound, the webcams to the others;
/// one taken away leaves the rest where it is, and the next one takes its
/// slot under a new number.
#[test]
fn each_video_keeps_its_slot_and_a_new_one_takes_a_free_slot() {
    let mut list = ViewList::default();
    list.show(&[share(4), webcam(4), share(5), webcam(6), share(6)]);
    let first = [(0, 4, 1), (1, 5, 3), (2, 6, 5), (3, 4, 2), (4, 6, 4)];
    assert_eq!(places(&list), first);
    list.show(&[webcam(6), share(6), share(4)]);
    assert_eq!(places(&list), [(0, 4, 1), (2, 6, 5), (4, 6, 4)]);
    list.show(&[share(7), webcam(8), webcam(6), share(6), share(4)]);
    let after = [(0, 4, 1), (1, 7, 6), (2, 6, 5), (3, 8, 7), (4, 6, 4)];
    assert_eq!(places(&list), after);
    // Swapped in one go: another number, so another video.
    list.show(&[share(9), share(6), share(4)]);
    assert_eq!(places(&list), [(0, 4, 1), (1, 9, 8), (2, 6, 5)]);
}

/// F465, F466, F468: another version, a pause and the sound change neither the
/// slot nor the number; a pause and a webcam have no sound.
#[test]
fn a_change_of_version_or_sound_keeps_the_view() {
    let mut list = ViewList::default();
    let states = [
        (ViewVersion::Full, ViewAudio::On, ViewAudio::On),
        (ViewVersion::Light, ViewAudio::On, ViewAudio::On),
        (ViewVersion::Paused, ViewAudio::On, ViewAudio::Off),
        (ViewVersion::Full, ViewAudio::Off, ViewAudio::Off),
    ];
    for (version, asked, given) in states {
        list.show(&[wanted(ALICE, VideoKind::Share, version, asked)]);
        let (number, _) = list.next().expect("a list to send");
        let [view] = list.wanted().as_slice() else {
            panic!("one view: {:?}", list.wanted());
        };
        assert_eq!((view.version, view.audio), (version, given));
        assert_eq!(places(&list), [(0, ALICE, 1)]);
        assert!(list.accepted(number) && !list.is_due());
    }
    let loud = wanted(ALICE, VideoKind::Webcam, ViewVersion::Full, ViewAudio::On);
    list.show(&[loud]);
    assert_eq!(list.wanted().as_slice()[0].audio, ViewAudio::Off);
}

/// 3 shares and 16 webcams at most; one too many, or the same twice, is left
/// out without costing the others their place.
#[test]
fn nineteen_videos_fit_and_no_more() {
    let mut list = ViewList::default();
    let shares = (1..=4).map(share);
    let webcams = (1..=17).map(webcam);
    let all: Vec<_> = shares.chain(webcams).chain([share(1), webcam(2)]).collect();
    list.show(&all);
    let slots: Vec<_> = places(&list).iter().map(|(slot, ..)| *slot).collect();
    assert_eq!(slots, (0..19).collect::<Vec<_>>());
    let views = list.wanted().as_slice();
    assert!(views.iter().all(|view| view.slot.kind() == view.kind));
}

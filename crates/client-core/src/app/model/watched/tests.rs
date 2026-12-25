//! Tests of the list of watched videos.

use disvoice_protocol::UserId;

use super::super::share_viewer::ViewerOrigin;
use super::*;
use crate::app::viewer_window::ScreenRect;

fn video(id: u64, kind: VideoKind) -> VideoId {
    let user = UserId::new(id).unwrap();
    VideoId { user, kind }
}

fn share(id: u64) -> VideoId {
    video(id, VideoKind::Share)
}

fn webcam(id: u64) -> VideoId {
    video(id, VideoKind::Webcam)
}

fn list(videos: &[VideoId]) -> WatchList {
    let mut list = WatchList::default();
    for video in videos {
        list.add(*video, UserVolume::default());
    }
    list
}

fn heard(list: &WatchList) -> Vec<VideoId> {
    let on = list.iter().filter(|watched| watched.sound == ViewAudio::On);
    on.map(|watched| watched.video).collect()
}

/// F463: a share is heard if it is the only one; a webcam never is, and does
/// not count.
#[test]
fn only_a_share_added_alone_is_heard() {
    let mut list = list(&[webcam(1), share(1), share(2), webcam(2), share(3)]);
    assert_eq!(heard(&list), [share(1)]);
    // Turned on by hand, together; without effect on a webcam.
    list.toggle_sound(share(3));
    list.toggle_sound(webcam(2));
    assert_eq!(heard(&list), [share(1), share(3)]);
    // None turns on by itself.
    list.retain(|watched| watched.video != share(1) && watched.video != share(3));
    assert_eq!(heard(&list), []);
    list.add(share(4), UserVolume::default());
    assert_eq!(heard(&list), [], "share 2 is still watched");
}

/// Added twice, a video keeps its state.
#[test]
fn a_video_is_watched_once() {
    let mut list = list(&[share(1)]);
    list.toggle_sound(share(1));
    list.add(share(1), UserVolume::default());
    assert_eq!(list.iter().count(), 1);
    assert_eq!(heard(&list), []);
}

/// F462: one large at a time, among those of the call view; it goes with its
/// video, and with its move to a window, not with its fullscreen.
#[test]
fn the_large_one_is_in_the_call_view() {
    let mut list = list(&[share(1), webcam(2), share(4)]);
    list.toggle_large(share(3));
    assert_eq!(list.large(), None, "not watched");
    list.toggle_large(share(1));
    list.toggle_large(webcam(2));
    assert_eq!(list.large(), Some(webcam(2)));
    list.toggle_large(webcam(2));
    assert_eq!(list.large(), None);
    list.toggle_large(share(1));
    list.move_to(share(1), ViewerPlace::Fullscreen(ViewerOrigin::Call));
    assert_eq!(list.large(), Some(share(1)));
    list.move_to(share(1), ViewerPlace::Window);
    assert_eq!(list.large(), None);
    list.toggle_large(share(1));
    assert_eq!(list.large(), None, "in its window");
    list.toggle_large(webcam(2));
    list.retain(|watched| watched.video != webcam(2));
    assert_eq!(list.large(), None);
}

/// F462: with no other share left in the call view, the large one is a share
/// like the others: the next one added is the same size. A webcam alone stays
/// large, its place being elsewhere (F479).
#[test]
fn the_large_one_left_alone_is_no_longer_large() {
    let three = || {
        let mut list = list(&[share(1), share(2), webcam(3)]);
        list.toggle_large(share(1));
        list
    };
    let mut stopped = three();
    stopped.retain(|watched| watched.video != share(2));
    assert_eq!(stopped.large(), None);
    let mut moved = three();
    moved.move_to(share(2), ViewerPlace::Fullscreen(ViewerOrigin::Call));
    assert_eq!(moved.large(), Some(share(1)), "its place is kept");
    moved.move_to(share(2), ViewerPlace::Window);
    assert_eq!(moved.large(), None);
    let mut webcam_left = three();
    webcam_left.retain(|watched| watched.video != webcam(3));
    assert_eq!(
        webcam_left.large(),
        Some(share(1)),
        "share 2 is still there"
    );
    let mut webcam_large = three();
    webcam_large.toggle_large(webcam(3));
    webcam_large.retain(|watched| watched.video != share(1));
    assert_eq!(webcam_large.large(), Some(webcam(3)));
    webcam_large.retain(|watched| watched.video != share(2));
    assert_eq!(webcam_large.large(), Some(webcam(3)));
    let mut back = three();
    back.toggle_large(webcam(3));
    back.retain(|watched| watched.video != share(2));
    back.toggle_large(share(1));
    assert_eq!(
        back.large(),
        None,
        "the only share left has the whole place"
    );
}

/// F482: a webcam is over the share of the same person, wherever it is
/// watched, unless the webcam is itself large or apart.
#[test]
fn a_small_webcam_is_over_the_share_of_its_owner() {
    let mut list = list(&[webcam(1), webcam(2), share(1)]);
    let carrier = |list: &WatchList, id| {
        let carrier = list.carrier(webcam(id));
        carrier.map(|watched| (watched.video, watched.place))
    };
    assert_eq!(carrier(&list, 1), Some((share(1), ViewerPlace::Call)));
    assert_eq!(carrier(&list, 2), None, "no share");
    assert_eq!(list.carrier(share(1)), None);
    let full = ViewerPlace::Fullscreen(ViewerOrigin::Window);
    for place in [ViewerPlace::Window, full] {
        list.move_to(share(1), place);
        assert_eq!(carrier(&list, 1), Some((share(1), place)));
    }
    list.toggle_large(webcam(1));
    assert_eq!(carrier(&list, 1), None, "large");
    list.toggle_large(webcam(1));
    let full = ViewerPlace::Fullscreen(ViewerOrigin::Call);
    for place in [ViewerPlace::Window, full] {
        list.move_to(webcam(1), place);
        assert_eq!(carrier(&list, 1), None, "{place:?}");
    }
    list.move_to(webcam(1), ViewerPlace::Call);
    assert!(carrier(&list, 1).is_some());
    list.retain(|watched| watched.video != share(1));
    assert_eq!(carrier(&list, 1), None);
}

/// F468: a video moved to another place is measured again there.
#[test]
fn a_move_forgets_the_size() {
    let mut list = list(&[webcam(1)]);
    list.get_mut(webcam(1)).unwrap().drawn = Some(DrawnSize::Large);
    assert_eq!(list.get(webcam(1)).unwrap().settled, None);
    list.settle_sizes();
    assert_eq!(list.get(webcam(1)).unwrap().settled, Some(DrawnSize::Large));
    list.move_to(webcam(1), ViewerPlace::Window);
    let moved = list.get(webcam(1)).unwrap();
    assert_eq!((moved.drawn, moved.settled), (None, None));
}

/// F154: the place of a window is given once, when it closes, whether its
/// video stays or not.
#[test]
fn the_place_of_a_closed_window_is_given_once() {
    let placement = |x| WindowPlacement {
        screen: "main".into(),
        bounds: ScreenRect::new(x, 0, 800, 450).unwrap(),
    };
    let mut list = list(&[share(1), share(2)]);
    for (id, x) in [(1, 10), (2, 20)] {
        list.move_to(share(id), ViewerPlace::Window);
        list.get_mut(share(id)).unwrap().moved = Some(placement(x));
    }
    let closed = |x| vec![(VideoKind::Share, placement(x))];
    assert_eq!(list.closed_windows(), []);
    list.move_to(share(1), ViewerPlace::Call);
    assert_eq!(list.closed_windows(), closed(10));
    assert_eq!(list.closed_windows(), []);
    list.retain(|watched| watched.video != share(2));
    assert_eq!(list.closed_windows(), closed(20));
    assert_eq!(list.closed_windows(), []);
}

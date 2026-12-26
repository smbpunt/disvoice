//! Webcam in a bubble over the share of the same person (F482), without a
//! network: tile, window and fullscreen, moved and hidden for me alone.

use std::time::Duration;

use disvoice_protocol::{ServerMessage, ShareAudio, ShareStopReason};

use super::call::call;
use super::share::{A, share_request, started};
use super::share_watch::{CAROLE, accept_lists, share, two_shares, watch};
use super::storage::{TestClock, advance};
use super::videos::{FULL, LIGHT, OFF, ON, PAUSED, act, done, wanted, webcam};
use super::webcams::{on, photo, picture};
use super::{BOB, DISCUSSION, Harness, SALON, channel, user};
use crate::app::intent::{Intent, ProfileIntent, VideoIntent};
use crate::app::model::bubble::{BubblePlace, BubbleRoom, BubbleSizes};
use crate::app::model::share_viewer::{ViewerOrigin, ViewerPlace};
use crate::app::view::{BubbleView, TileStage, VideoButton, ViewerView};
use crate::app::window_follow::WindowOf;
use crate::desktop::{WindowLook, WindowSeen};

/// Bob shares and films himself; his webcam alone is seen.
fn both() -> Harness {
    let mut harness = two_shares();
    harness.model.storage.clock = std::sync::Arc::new(TestClock::stopped());
    harness.message(A, on(BOB));
    accept_lists(&mut harness);
    harness
}

/// Same, his share watched too.
fn watched() -> Harness {
    let mut harness = both();
    watch(&mut harness, BOB);
    accept_lists(&mut harness);
    harness
}

fn viewer(harness: &Harness) -> ViewerView {
    let viewers = harness.view().share.viewers.into_iter();
    let mut shares = viewers.filter(|viewer| viewer.video == share(BOB));
    shares.next().expect("Bob's share")
}

fn bubble(harness: &Harness) -> Option<BubbleView> {
    viewer(harness).bubble.map(|bubble| *bubble)
}

fn buttons(bubble: &BubbleView) -> Vec<VideoButton> {
    let buttons = bubble.tile.buttons.iter();
    buttons.map(|button| button.button).collect()
}

fn seat_empty(harness: &Harness) -> bool {
    let webcams = call(harness).expect("call view").webcams;
    webcams.seat(user(BOB)).is_none()
}

/// A place dragged to, in a room of 800 by 450 points.
fn dragged(at: (f32, f32)) -> BubblePlace {
    let room = BubbleRoom {
        room: (800.0, 450.0),
        picture: Some((1920, 1080)),
        sizes: BubbleSizes {
            margin: 10.0,
            least: 90.0,
            most: 300.0,
        },
    };
    room.place_at(at)
}

fn window(harness: &mut Harness, window: WindowOf, seen: WindowSeen) {
    let look = WindowLook {
        seen,
        fullscreen: false,
        overlapped: false,
    };
    act(harness, VideoIntent::Window(window, Some(look)));
    advance(harness, Duration::from_millis(300));
    harness.model.settle_videos(&harness.states);
}

/// F482: their share watched, the webcam leaves the place of the photo for the
/// share; not watched any more, it goes back there.
#[test]
fn the_webcam_follows_the_share_that_is_watched() {
    let mut harness = both();
    picture(&harness, BOB);
    watch(&mut harness, BOB);
    accept_lists(&mut harness);
    let shown = bubble(&harness).expect("over the share");
    assert_eq!(shown.tile.viewer.video, webcam(BOB));
    assert_eq!(shown.place, BubblePlace::default());
    assert!(seat_empty(&harness), "their photo in the row");
    let tiles = harness.view().tiles_on_screen();
    assert_eq!(tiles.len(), 1, "one tile, the bubble within it");
    let expected = [(share(BOB), FULL, ON), (webcam(BOB), LIGHT, OFF)];
    assert_eq!(wanted(&harness), expected);
    done(&mut harness, VideoIntent::StopWatching(share(BOB)));
    picture(&harness, BOB);
}

/// F482: the bubble of one is not on the share of another.
#[test]
fn a_bubble_is_on_the_share_of_its_owner_only() {
    let mut harness = both();
    watch(&mut harness, CAROLE);
    accept_lists(&mut harness);
    let viewers = harness.view().share.viewers;
    assert!(viewers.iter().all(|viewer| viewer.bubble.is_none()));
    picture(&harness, BOB);
}

/// F482: in the grid, in the window of the share and in fullscreen, at the
/// place it was moved to; taken elsewhere from the call view alone.
#[test]
fn the_bubble_is_in_the_three_places() {
    let mut harness = watched();
    watch(&mut harness, CAROLE);
    accept_lists(&mut harness);
    let place = dragged((30.0, 40.0));
    act(&mut harness, VideoIntent::MoveBubble(user(BOB), place));
    let shown = bubble(&harness).expect("in the grid");
    assert_eq!((shown.place, shown.tile.stage), (place, TileStage::Video));
    assert_eq!(
        shown.tile.click,
        Some(VideoIntent::ToggleLarge(webcam(BOB)))
    );
    assert_eq!(buttons(&shown).len(), 4);
    for (go, at) in [
        (VideoIntent::OpenWindow(share(BOB)), ViewerPlace::Window),
        (
            VideoIntent::ToggleFullscreen(share(BOB)),
            ViewerPlace::Fullscreen(ViewerOrigin::Window),
        ),
    ] {
        done(&mut harness, go);
        assert_eq!(viewer(&harness).place, at);
        let shown = bubble(&harness).expect("still there");
        assert_eq!((shown.place, shown.tile.click), (place, None), "{at:?}");
        assert_eq!(buttons(&shown), [VideoButton::Hide], "{at:?}");
        assert!(seat_empty(&harness));
        let webcam = wanted(&harness).into_iter();
        let mut webcam = webcam.filter(|asked| asked.0 == super::videos::webcam(BOB));
        assert_eq!(webcam.next().map(|asked| asked.1), Some(LIGHT), "{at:?}");
    }
}

/// F482, F465, F467: what is received of it follows the window of the share,
/// not the main one.
#[test]
fn a_bubble_is_received_where_the_share_is_seen() {
    let mut harness = watched();
    let version = |harness: &Harness| {
        let mut asked = wanted(harness).into_iter();
        let asked = asked.find(|asked| asked.0 == webcam(BOB));
        asked.expect("asked for").1
    };
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(version(&harness), PAUSED, "behind a chat");
    done(&mut harness, VideoIntent::OpenWindow(share(BOB)));
    assert_eq!(version(&harness), LIGHT, "in its window");
    window(&mut harness, WindowOf::Main, WindowSeen::Reduced);
    assert_eq!(version(&harness), LIGHT);
    let apart = WindowOf::Separate(share(BOB));
    window(&mut harness, apart, WindowSeen::Reduced);
    assert_eq!(version(&harness), PAUSED);
    window(&mut harness, apart, WindowSeen::Visible);
    done(&mut harness, VideoIntent::ToggleFullscreen(share(BOB)));
    window(&mut harness, apart, WindowSeen::Covered);
    assert_eq!(version(&harness), LIGHT, "in fullscreen");
    let full = WindowOf::Fullscreen(share(BOB));
    window(&mut harness, full, WindowSeen::Covered);
    assert_eq!(version(&harness), PAUSED);
}

/// F482: moved for me alone, nothing leaves; the place lasts as long as the
/// share, hidden or not watched meanwhile, and no longer.
#[test]
fn the_place_lasts_as_long_as_the_share() {
    let mut harness = watched();
    let place = dragged((100.0, 20.0));
    let commands = act(&mut harness, VideoIntent::MoveBubble(user(BOB), place));
    assert_eq!(share_request(&commands), None);
    let kept = |harness: &Harness| bubble(harness).expect("shown").place;
    assert_eq!(kept(&harness), place);
    done(&mut harness, VideoIntent::StopWatching(webcam(BOB)));
    done(&mut harness, VideoIntent::Watch(webcam(BOB)));
    assert_eq!(kept(&harness), place);
    done(&mut harness, VideoIntent::StopWatching(share(BOB)));
    done(&mut harness, VideoIntent::Watch(share(BOB)));
    assert_eq!(kept(&harness), place);
    harness.message(
        A,
        ServerMessage::ShareStopped {
            user_id: user(BOB),
            channel_id: channel(SALON),
            reason: ShareStopReason::Stopped,
        },
    );
    harness.message(A, started(BOB, ShareAudio::WithAudio));
    done(&mut harness, VideoIntent::Watch(share(BOB)));
    assert_eq!(kept(&harness), BubblePlace::default(), "another share");
}

/// F482: without a bubble there is nothing to move.
#[test]
fn only_a_bubble_is_moved() {
    let mut harness = both();
    let place = dragged((0.0, 0.0));
    act(&mut harness, VideoIntent::MoveBubble(user(BOB), place));
    watch(&mut harness, BOB);
    assert_eq!(
        bubble(&harness).expect("shown").place,
        BubblePlace::default()
    );
}

/// F482, F478: hidden from the bubble, it is not received any more, the share
/// goes on; what shows it again is at the place of the photo.
#[test]
fn a_bubble_can_be_hidden() {
    let mut harness = watched();
    done(&mut harness, VideoIntent::OpenWindow(share(BOB)));
    let hide = bubble(&harness).expect("shown").tile.buttons.remove(0);
    assert_eq!(hide.label, "Masquer la webcam");
    done(&mut harness, hide.intent.expect("active"));
    assert_eq!(bubble(&harness), None);
    assert_eq!(wanted(&harness), [(share(BOB), FULL, ON)]);
    let (_, show) = photo(&harness, BOB).button.expect("shown again");
    done(&mut harness, show);
    assert!(bubble(&harness).is_some());
}

/// F479: made large from the bubble, it has a tile of its own beside the
/// share, and goes back over it.
#[test]
fn a_bubble_can_be_made_large() {
    let mut harness = watched();
    let click = bubble(&harness).expect("shown").tile.click;
    done(&mut harness, click.expect("a click enlarges"));
    assert_eq!(bubble(&harness), None);
    let tiles = harness.view().tiles_on_screen();
    let videos: Vec<_> = tiles.iter().map(|tile| tile.viewer.video).collect();
    assert_eq!(videos.len(), 2);
    let large = tiles.iter().find(|tile| tile.viewer.large);
    let back = large.expect("the webcam").click.expect("back");
    done(&mut harness, back);
    assert!(bubble(&harness).is_some());
}

/// F154: the windows of a share are not under what is open in the main one:
/// neither is its bubble.
#[test]
fn a_bubble_moves_under_a_blocking_window() {
    let mut harness = watched();
    done(&mut harness, VideoIntent::OpenWindow(share(BOB)));
    harness.intent(Intent::RemoveServer(A));
    let place = dragged((0.0, 0.0));
    act(&mut harness, VideoIntent::MoveBubble(user(BOB), place));
    assert_eq!(bubble(&harness).expect("shown").place, place);
    assert!(harness.view().modal.is_some(), "the window stays");
}

/// F482: moved in the window of the share, the menus open in the main one
/// stay.
#[test]
fn a_bubble_that_moves_closes_no_menu() {
    let mut harness = watched();
    done(&mut harness, VideoIntent::OpenWindow(share(BOB)));
    let status = Intent::Profile(ProfileIntent::ToggleStatusMenu);
    for (menu, open) in [
        (
            Intent::ToggleServerMenu,
            server_menu as fn(&Harness) -> bool,
        ),
        (status, status_menu),
    ] {
        harness.intent(menu);
        assert!(open(&harness));
        let moved = VideoIntent::MoveBubble(user(BOB), dragged((0.0, 0.0)));
        act(&mut harness, moved);
        assert!(open(&harness), "still open");
    }
}

fn server_menu(harness: &Harness) -> bool {
    harness.server_view().menu.is_some()
}

fn status_menu(harness: &Harness) -> bool {
    harness.model.presence.menu
}

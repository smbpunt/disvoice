//! Webcam shown as a share is (F479), without a network: large, in a window of
//! its own, fullscreen, and back to its owner's place.

use super::call::call;
use super::share::A;
use super::share_watch::{CAROLE, accept_lists, share, two_shares, watch};
use super::videos::{FULL, LIGHT, OFF, ON, act, done, wanted, webcam};
use super::webcams::{bob_films, on, photo, picture};
use super::{BOB, Harness, user};
use crate::app::intent::VideoIntent;
use crate::app::model::share_viewer::{ViewerOrigin, ViewerPlace};
use crate::app::view::{MosaicView, TileStage, TileView, VideoButton, ViewerView};

fn mosaic(harness: &Harness) -> Option<MosaicView> {
    harness.view().mosaic().cloned()
}

fn viewer(harness: &Harness) -> ViewerView {
    let viewers = harness.view().share.viewers.into_iter();
    let mut webcams = viewers.filter(|viewer| viewer.video == webcam(BOB));
    webcams.next().expect("received")
}

fn buttons(tile: &TileView) -> Vec<VideoButton> {
    tile.buttons.iter().map(|button| button.button).collect()
}

fn press(harness: &mut Harness, tile: &TileView, button: VideoButton) {
    let mut found = tile.buttons.iter();
    let found = found.find(|view| view.button == button).expect("button");
    done(harness, found.intent.expect("active"));
}

/// Is Bob's webcam at his place?
fn seated(harness: &Harness) -> bool {
    let webcams = call(harness).expect("call view").webcams;
    webcams.seat(user(BOB)).is_some()
}

/// F479: a click on the rectangle, or its button, makes it large, the others
/// in the row above; without any share, a click brings it back too.
#[test]
fn a_click_makes_a_webcam_large_and_brings_it_back() {
    for by_button in [false, true] {
        let mut harness = bob_films();
        let seat = picture(&harness, BOB);
        let small = [
            VideoButton::Enlarge,
            VideoButton::Fullscreen,
            VideoButton::OpenWindow,
            VideoButton::Hide,
        ];
        assert_eq!(buttons(&seat), small);
        if by_button {
            press(&mut harness, &seat, VideoButton::Enlarge);
        } else {
            done(&mut harness, seat.click.expect("a click enlarges"));
        }
        let large = mosaic(&harness).expect("a tile");
        assert_eq!((large.shape.shares, large.shape.large), (1, Some(0)));
        let tile = large.tiles[0].clone();
        assert_eq!(tile.viewer.video, webcam(BOB));
        assert!(tile.viewer.large && !tile.viewer.seated());
        assert_eq!(tile.viewer.sound, None, "no sound of its own");
        let grid = [&[VideoButton::Grid], &small[1..]].concat();
        assert_eq!(buttons(&tile), grid);
        assert!(!seated(&harness), "their photo in the row");
        assert_eq!(wanted(&harness), [(webcam(BOB), FULL, OFF)]);
        if by_button {
            press(&mut harness, &tile, VideoButton::Grid);
        } else {
            done(&mut harness, tile.click.expect("a click goes back"));
        }
        assert_eq!(mosaic(&harness), None);
        picture(&harness, BOB);
    }
}

/// F479, F462: beside shares, one large at a time; the last share stopped, the
/// webcam stays large, and can still go back.
#[test]
fn a_large_webcam_among_shares() {
    let mut harness = two_shares();
    harness.message(A, on(BOB));
    watch(&mut harness, CAROLE);
    accept_lists(&mut harness);
    done(&mut harness, VideoIntent::ToggleLarge(webcam(BOB)));
    let both = mosaic(&harness).expect("two tiles");
    assert_eq!((both.shape.shares, both.shape.large), (2, Some(0)));
    let asked = [(share(CAROLE), LIGHT, ON), (webcam(BOB), FULL, OFF)];
    assert_eq!(wanted(&harness), asked);
    done(&mut harness, VideoIntent::StopWatching(share(CAROLE)));
    let alone = mosaic(&harness).expect("the webcam");
    assert_eq!((alone.shape.shares, alone.shape.large), (1, Some(0)));
    done(&mut harness, alone.tiles[0].click.expect("back"));
    picture(&harness, BOB);

    // Large, then the share clicked: it has the whole place again.
    watch(&mut harness, CAROLE);
    done(&mut harness, VideoIntent::ToggleLarge(webcam(BOB)));
    let click = mosaic(&harness).expect("two tiles").tiles;
    let click = click.iter().find(|tile| tile.viewer.video == share(CAROLE));
    done(
        &mut harness,
        click.expect("the share").click.expect("click"),
    );
    let mosaic = mosaic(&harness).expect("the share");
    assert_eq!((mosaic.shape.shares, mosaic.shape.large), (1, None));
    picture(&harness, BOB);
}

/// F479: in a window of its own, with its reminder; it leaves the call view
/// and comes back to its place.
#[test]
fn a_webcam_goes_to_its_window_and_back() {
    let mut harness = bob_films();
    let seat = picture(&harness, BOB);
    press(&mut harness, &seat, VideoButton::OpenWindow);
    let apart = viewer(&harness);
    assert_eq!(apart.place, ViewerPlace::Window);
    assert_eq!(apart.window_stop_label(), "Masquer la webcam");
    assert_eq!(
        apart.reminder.as_deref(),
        Some("Webcam de bob ouverte dans une fenêtre")
    );
    assert!(harness.view().tiles_on_screen().is_empty());
    assert!(!seated(&harness));
    assert_eq!(wanted(&harness), [(webcam(BOB), FULL, OFF)]);
    done(&mut harness, VideoIntent::BringBack(webcam(BOB)));
    picture(&harness, BOB);
}

/// F479: fullscreen from its place, from large and from its window; Escape
/// goes back where it came from.
#[test]
fn a_webcam_goes_fullscreen_and_back() {
    let cam = webcam(BOB);
    let mut harness = bob_films();
    let seat = picture(&harness, BOB);
    press(&mut harness, &seat, VideoButton::Fullscreen);
    let place = ViewerPlace::Fullscreen(ViewerOrigin::Call);
    assert_eq!(viewer(&harness).place, place);
    assert_eq!(picture(&harness, BOB).stage, TileStage::Fullscreen);
    // Nothing is under it there: the wait for its picture is written.
    assert!(!viewer(&harness).seated());
    act(&mut harness, VideoIntent::ExitFullscreen(cam));
    assert!(viewer(&harness).seated());
    assert_eq!(picture(&harness, BOB).stage, TileStage::Video);

    done(&mut harness, VideoIntent::ToggleLarge(cam));
    done(&mut harness, VideoIntent::ToggleFullscreen(cam));
    let large = mosaic(&harness).expect("its place is kept");
    assert_eq!(large.tiles[0].stage, TileStage::Fullscreen);
    assert_eq!(large.tiles[0].click, None);
    done(&mut harness, VideoIntent::ExitFullscreen(cam));
    assert!(viewer(&harness).large);

    done(&mut harness, VideoIntent::OpenWindow(cam));
    done(&mut harness, VideoIntent::ToggleFullscreen(cam));
    assert_eq!(
        viewer(&harness).place,
        ViewerPlace::Fullscreen(ViewerOrigin::Window)
    );
    done(&mut harness, VideoIntent::ExitFullscreen(cam));
    assert_eq!(viewer(&harness).place, ViewerPlace::Window);
}

/// F478, F479: hidden while it is large, it leaves its place to the photo.
#[test]
fn a_large_webcam_can_be_hidden() {
    let mut harness = bob_films();
    done(&mut harness, VideoIntent::ToggleLarge(webcam(BOB)));
    let tile = mosaic(&harness).expect("a tile").tiles.remove(0);
    press(&mut harness, &tile, VideoButton::Hide);
    assert!(wanted(&harness).is_empty());
    assert_eq!(mosaic(&harness), None);
    let (_, show) = photo(&harness, BOB).button.expect("shown again");
    done(&mut harness, show);
    assert!(!viewer(&harness).large, "at its place again");
}

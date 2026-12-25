//! Tiles of the videos watched in the call view (F461 to F463, F467),
//! without a network: what each shows, what each of its buttons does, and
//! "Watch", "Watch all" and "Stop watching" in the channel list. Where the
//! tiles go is tested with `mosaic_layout`.

use disvoice_protocol::{ServerMessage, ShareStopReason, ViewAudio};

use super::call::salon_item;
use super::share::{A, share_commands};
use super::share_watch::{CAROLE, accept_lists, share, two_shares, watch};
use super::videos::{LIGHT, done, everything, wanted, webcam};
use super::{BOB, DISCUSSION, Harness, SALON, channel, open_card, user};
use crate::app::intent::{Intent, VideoIntent};
use crate::app::model::share_viewer::{ViewerOrigin, ViewerPlace};
use crate::app::view::{MosaicView, TileStage, TileView, VideoButton};
use crate::media::VideoId;

fn mosaic(harness: &Harness) -> MosaicView {
    harness.view().mosaic().cloned().expect("videos watched")
}

fn tile(harness: &Harness, video: VideoId) -> TileView {
    let tiles = mosaic(harness).tiles.into_iter();
    let mut tiles = tiles.filter(|tile| tile.viewer.video == video);
    tiles.next().expect("tile")
}

fn buttons(harness: &Harness, video: VideoId) -> Vec<VideoButton> {
    let tile = tile(harness, video);
    tile.buttons.iter().map(|button| button.button).collect()
}

/// Presses this button of the tile, as it is drawn: its label, and what it
/// sends.
fn press(harness: &mut Harness, video: VideoId, button: VideoButton) -> String {
    let tile = tile(harness, video);
    let mut found = tile.buttons.into_iter();
    let found = found.find(|view| view.button == button).expect("button");
    done(harness, found.intent.expect("active"));
    found.label
}

/// Bob and Carole watched together, Bob heard.
fn two_watched() -> Harness {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    watch(&mut harness, CAROLE);
    harness
}

/// F462: alone, a share has the whole place: nothing to resize, its name only
/// with its buttons.
#[test]
fn a_tile_alone_cannot_be_resized() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let mosaic = mosaic(&harness);
    assert_eq!((mosaic.shape.shares, mosaic.shape.large), (1, None));
    let [tile] = &mosaic.tiles[..] else {
        panic!("one tile");
    };
    assert_eq!((tile.click, tile.named), (None, false));
    let expected = [
        VideoButton::Mute,
        VideoButton::Fullscreen,
        VideoButton::OpenWindow,
        VideoButton::Stop,
    ];
    assert_eq!(buttons(&harness, share(BOB)), expected);
}

/// F462: a click on a tile, or its button, makes it large; again, and it goes
/// back to the grid. The tiles stay in the order they were added.
#[test]
fn a_click_makes_a_tile_large_then_goes_back_to_the_grid() {
    let mut harness = two_watched();
    let large = |harness: &Harness| {
        let mosaic = mosaic(harness);
        let videos: Vec<_> = mosaic.tiles.iter().map(|tile| tile.viewer.video).collect();
        assert_eq!(videos, [share(BOB), share(CAROLE)]);
        assert!(mosaic.tiles.iter().all(|tile| tile.named));
        assert_eq!(mosaic.shape.shares, 2);
        mosaic.shape.large
    };
    assert_eq!(large(&harness), None);
    for (video, rank) in [(share(BOB), 0), (share(CAROLE), 1)] {
        let click = tile(&harness, video).click.expect("click");
        done(&mut harness, click);
        assert_eq!(large(&harness), Some(rank));
    }
    let label = press(&mut harness, share(CAROLE), VideoButton::Grid);
    assert_eq!(
        (label.as_str(), large(&harness)),
        ("Revenir à la grille", None)
    );
    let label = press(&mut harness, share(BOB), VideoButton::Enlarge);
    assert_eq!(
        (label.as_str(), large(&harness)),
        ("Mettre en grand", Some(0))
    );
    let click = tile(&harness, share(BOB)).click.expect("click");
    done(&mut harness, click);
    assert_eq!(large(&harness), None);
}

/// F463: the sound button of a tile changes that share only, and its volume
/// is its own.
#[test]
fn each_tile_has_its_sound() {
    let mut harness = two_watched();
    let sounds = |harness: &Harness| -> Vec<_> {
        let views = harness.model.share.views.wanted().as_slice().iter();
        views.map(|view| view.audio == ViewAudio::On).collect()
    };
    assert_eq!(sounds(&harness), [true, false]);
    let label = press(&mut harness, share(CAROLE), VideoButton::Unmute);
    assert_eq!(
        (label.as_str(), sounds(&harness)),
        ("Activer le son", vec![true, true])
    );
    let label = press(&mut harness, share(BOB), VideoButton::Mute);
    assert_eq!(
        (label.as_str(), sounds(&harness)),
        ("Couper le son", vec![false, true])
    );
    let slider = |harness: &Harness, video| {
        let sound = tile(harness, video).viewer.sound.expect("sound");
        sound.volume.slider
    };
    assert_ne!(
        slider(&harness, share(BOB)),
        slider(&harness, share(CAROLE))
    );
}

/// F462: a tile in fullscreen keeps its place, with the button that leaves
/// it; the others do not move.
#[test]
fn a_tile_in_fullscreen_keeps_its_place() {
    let mut harness = two_watched();
    accept_lists(&mut harness);
    let before = mosaic(&harness).shape;
    press(&mut harness, share(BOB), VideoButton::Fullscreen);
    assert_eq!(mosaic(&harness).shape, before);
    let bob = tile(&harness, share(BOB));
    assert_eq!((bob.stage, bob.click), (TileStage::Fullscreen, None));
    assert_eq!(tile(&harness, share(CAROLE)).stage, TileStage::Video);
    press(&mut harness, share(BOB), VideoButton::ExitFullscreen);
    assert_eq!(tile(&harness, share(BOB)).stage, TileStage::Video);
}

/// F461, F462: one opened in its window leaves its tile, and the other takes
/// the whole place; "Stop watching" removes its own only.
#[test]
fn a_window_and_stop_remove_one_tile() {
    let mut harness = two_watched();
    press(&mut harness, share(BOB), VideoButton::OpenWindow);
    let place = |harness: &Harness| harness.model.share.watched.get(share(BOB)).unwrap().place;
    assert_eq!(place(&harness), ViewerPlace::Window);
    assert_eq!(mosaic(&harness).shape.shares, 1);
    assert_eq!(tile(&harness, share(CAROLE)).click, None);
    done(&mut harness, VideoIntent::ToggleFullscreen(share(BOB)));
    assert_eq!(
        place(&harness),
        ViewerPlace::Fullscreen(ViewerOrigin::Window)
    );
    assert_eq!(mosaic(&harness).shape.shares, 1);
    press(&mut harness, share(CAROLE), VideoButton::Stop);
    assert_eq!(harness.view().mosaic(), None);
    let watched = |video| harness.model.share.watched.get(video).is_some();
    assert!(watched(share(BOB)) && !watched(share(CAROLE)));
}

/// F467: a small window over the call takes every picture off the screen and
/// leaves the tiles where they are; nothing changes in what is received.
#[test]
fn a_panel_takes_every_picture_off_the_screen() {
    let mut harness = two_watched();
    done(&mut harness, VideoIntent::ToggleLarge(share(BOB)));
    let (shape, received) = (mosaic(&harness).shape, wanted(&harness));
    let stages = |harness: &Harness| -> Vec<_> {
        let tiles = mosaic(harness).tiles.into_iter();
        tiles.map(|tile| tile.stage).collect()
    };
    let commands = harness.intent(open_card(BOB));
    assert!(share_commands(&commands).is_empty(), "{commands:?}");
    assert_eq!(stages(&harness), [TileStage::Covered; 2]);
    assert_eq!(harness.view().tiles_on_screen(), []);
    assert_eq!(
        (mosaic(&harness).shape, wanted(&harness)),
        (shape, received)
    );
    let commands = harness.intent(Intent::Cancel);
    assert!(share_commands(&commands).is_empty(), "{commands:?}");
    assert_eq!(stages(&harness), [TileStage::Video; 2]);
    assert_eq!(harness.view().tiles_on_screen(), mosaic(&harness).tiles);
}

/// A webcam has no tile of its own among the shares, unless it is the large
/// one (F481).
#[test]
fn a_webcam_has_a_tile_only_when_large() {
    let mut harness = everything();
    done(&mut harness, VideoIntent::Watch(webcam(BOB)));
    assert_eq!(harness.view().mosaic(), None);
    done(&mut harness, VideoIntent::Watch(share(CAROLE)));
    assert_eq!(mosaic(&harness).shape.shares, 1);
    done(&mut harness, VideoIntent::ToggleLarge(webcam(BOB)));
    let shape = mosaic(&harness).shape;
    assert_eq!((shape.shares, shape.large), (2, Some(0)));
    let cam = buttons(&harness, webcam(BOB));
    assert!(!cam.contains(&VideoButton::Mute) && !cam.contains(&VideoButton::Unmute));
}

/// F461: in the channel list, each share has its button, and "Watch all"
/// comes with several shares, until all are watched.
#[test]
fn the_channel_list_watches_one_or_all() {
    let mut harness = two_shares();
    let row = |harness: &Harness| {
        let item = salon_item(harness);
        let shares = item.shares.iter();
        let buttons: Vec<_> = shares.map(|share| share.watch_button()).collect();
        (buttons, item.watch_all)
    };
    let all = Some(Intent::Video(VideoIntent::WatchAll));
    let (bob, carole) = (share(BOB), share(CAROLE));
    let watch = |video| Some(VideoIntent::Watch(video));
    let stop = |video| Some(VideoIntent::StopWatching(video));
    assert_eq!(
        row(&harness),
        (vec![watch(bob), watch(carole)], all.clone())
    );
    let (buttons, _) = row(&harness);
    done(&mut harness, buttons[1].expect("button"));
    assert_eq!(row(&harness), (vec![watch(bob), stop(carole)], all.clone()));
    accept_lists(&mut harness);
    harness.intent(row(&harness).1.expect("watch all"));
    assert_eq!(row(&harness), (vec![stop(bob), stop(carole)], None));
    let (buttons, _) = row(&harness);
    accept_lists(&mut harness);
    done(&mut harness, buttons[0].expect("button"));
    assert_eq!(row(&harness), (vec![watch(bob), stop(carole)], all));
    // A single share left: its own button is enough.
    let stopped = ServerMessage::ShareStopped {
        user_id: user(CAROLE),
        channel_id: channel(SALON),
        reason: ShareStopReason::Stopped,
    };
    harness.message(A, stopped);
    assert_eq!(row(&harness), (vec![watch(bob)], None));
}

/// F467: with a chat in place of the call, no tile; both come back with it,
/// as they were.
#[test]
fn the_tiles_come_back_with_the_call_view() {
    let mut harness = two_watched();
    done(&mut harness, VideoIntent::ToggleLarge(share(CAROLE)));
    let before = mosaic(&harness);
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(harness.view().mosaic(), None);
    accept_lists(&mut harness);
    let versions = wanted(&harness);
    assert!(versions.iter().all(|(_, version, _)| *version == LIGHT));
    harness.intent(Intent::OpenCall);
    assert_eq!(mosaic(&harness), before);
}

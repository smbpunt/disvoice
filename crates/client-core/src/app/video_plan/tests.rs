//! Tests of the rule of the versions and sounds, without a server nor a
//! screen.

use disvoice_protocol::UserId;

use super::*;
use crate::app::model::share_viewer::ViewerOrigin;

const FULL: ViewVersion = ViewVersion::Full;
const LIGHT: ViewVersion = ViewVersion::Light;
const PAUSED: ViewVersion = ViewVersion::Paused;

fn video(id: u64, kind: VideoKind) -> VideoId {
    let user = UserId::new(id).unwrap();
    VideoId { user, kind }
}

/// Share in the call view, its sound turned on.
fn share(id: u64) -> Candidate {
    Candidate {
        video: video(id, VideoKind::Share),
        place: ViewerPlace::Call,
        frame: Frame::Own,
        window: WindowSeen::Visible,
        size: None,
        sound: ViewAudio::On,
    }
}

fn webcam(id: u64, size: Option<DrawnSize>) -> Candidate {
    Candidate {
        video: video(id, VideoKind::Webcam),
        size,
        ..share(id)
    }
}

/// Call view on screen, nothing large.
fn scene(videos: &[Candidate]) -> Scene {
    Scene {
        main_window: WindowSeen::Visible,
        main_view: MainView::Call,
        large: None,
        videos: videos.to_vec(),
    }
}

fn versions(scene: &Scene) -> Vec<ViewVersion> {
    let plan = plan(scene);
    let planned = plan.iter();
    planned.map(|planned| planned.wanted.version).collect()
}

fn heard(scene: &Scene) -> Vec<bool> {
    let plan = plan(scene);
    let planned = plan.iter();
    planned
        .map(|planned| planned.wanted.audio == ViewAudio::On)
        .collect()
}

fn drawn(scene: &Scene) -> Vec<bool> {
    plan(scene).iter().map(|planned| planned.drawn).collect()
}

/// F468: alone, a share comes in full; with others in the grid, light.
#[test]
fn a_share_alone_is_full_and_two_or_three_are_light() {
    assert_eq!(versions(&scene(&[share(1)])), [FULL]);
    assert_eq!(versions(&scene(&[share(1), share(2)])), [LIGHT; 2]);
    let three = scene(&[share(1), share(2), share(3)]);
    assert_eq!(versions(&three), [LIGHT; 3]);
    assert_eq!(drawn(&three), [true; 3]);
    // The webcams do not count among the shares.
    let with_webcam = scene(&[share(1), webcam(2, None)]);
    assert_eq!(versions(&with_webcam), [FULL, LIGHT]);
}

/// F462, F468: the large one in full, the others light, whatever it is.
#[test]
fn the_large_one_is_full_and_the_others_light() {
    let mut scene = scene(&[share(1), share(2), webcam(3, None)]);
    scene.large = Some(video(2, VideoKind::Share));
    assert_eq!(versions(&scene), [LIGHT, FULL, LIGHT]);
    // A webcam large: even the only share becomes small.
    scene.videos.remove(1);
    scene.large = Some(video(3, VideoKind::Webcam));
    assert_eq!(versions(&scene), [LIGHT, FULL]);
}

/// F463: the version never decides the sound of a share that is received, and
/// a webcam has none.
#[test]
fn the_sound_is_the_one_chosen_and_a_webcam_has_none() {
    let mut silent = share(2);
    silent.sound = ViewAudio::Off;
    let mut scene = scene(&[share(1), silent, webcam(3, Some(DrawnSize::Large))]);
    assert_eq!(heard(&scene), [true, false, false]);
    scene.large = Some(video(2, VideoKind::Share));
    assert_eq!(heard(&scene), [true, false, false]);
}

/// F468: a share in its window or in fullscreen is full, and no longer counts
/// in the grid; in fullscreen from the call view, it keeps its place there.
#[test]
fn a_window_and_a_fullscreen_are_full() {
    let mut own = share(1);
    own.place = ViewerPlace::Window;
    assert_eq!(versions(&scene(&[own, share(2)])), [FULL, FULL]);
    assert_eq!(
        versions(&scene(&[own, share(2), share(3)])),
        [FULL, LIGHT, LIGHT]
    );
    own.place = ViewerPlace::Fullscreen(ViewerOrigin::Window);
    assert_eq!(versions(&scene(&[own, share(2)])), [FULL, FULL]);
    own.place = ViewerPlace::Fullscreen(ViewerOrigin::Call);
    assert_eq!(versions(&scene(&[own, share(2)])), [FULL, LIGHT]);
}

/// F467: call view not displayed: its shares come light, with their sound; its
/// webcams are paused. What has its own window does not change.
#[test]
fn without_the_call_view_shares_go_on_light_and_webcams_pause() {
    let mut own = webcam(3, Some(DrawnSize::Large));
    own.place = ViewerPlace::Window;
    let cam = webcam(2, Some(DrawnSize::Large));
    let mut scene = scene(&[share(1), cam, own]);
    assert_eq!(versions(&scene), [FULL, FULL, FULL]);
    scene.main_view = MainView::Elsewhere;
    assert_eq!(versions(&scene), [LIGHT, PAUSED, FULL]);
    assert_eq!(heard(&scene), [true, false, false]);
    assert_eq!(drawn(&scene), [false, false, true]);
}

/// F467: main window minimized or in the notification area, like a call view
/// not displayed; a separate window minimized, the same for its video alone.
#[test]
fn a_reduced_window_is_like_a_call_view_not_displayed() {
    let mut scene = scene(&[share(1), webcam(2, None)]);
    scene.main_window = WindowSeen::Reduced;
    assert_eq!(versions(&scene), [LIGHT, PAUSED]);
    assert_eq!(heard(&scene), [true, false]);
    scene.main_window = WindowSeen::Visible;
    scene.videos[0].place = ViewerPlace::Window;
    scene.videos[0].window = WindowSeen::Reduced;
    assert_eq!(versions(&scene), [LIGHT, LIGHT]);
    assert_eq!(heard(&scene), [true, false]);
    assert_eq!(drawn(&scene), [false, true]);
}

/// F465: what a fullscreen of Disvoice covers is paused and silent; the
/// fullscreen itself goes on.
#[test]
fn what_a_fullscreen_covers_is_cut() {
    let mut full = share(1);
    full.place = ViewerPlace::Fullscreen(ViewerOrigin::Call);
    let mut window = share(2);
    window.place = ViewerPlace::Window;
    window.window = WindowSeen::Covered;
    let mut scene = scene(&[full, window, share(3), webcam(4, None)]);
    scene.main_window = WindowSeen::Covered;
    assert_eq!(versions(&scene), [FULL, PAUSED, PAUSED, PAUSED]);
    assert_eq!(heard(&scene), [true, false, false, false]);
    assert_eq!(drawn(&scene), [true, false, false, false]);
    // Covered wins over the call view not displayed: no sound either.
    scene.main_view = MainView::Elsewhere;
    assert_eq!(versions(&scene), [FULL, PAUSED, PAUSED, PAUSED]);
    // On another screen, nothing is covered.
    scene.main_window = WindowSeen::Visible;
    scene.main_view = MainView::Call;
    scene.videos[1].window = WindowSeen::Visible;
    assert_eq!(heard(&scene), [true, true, true, false]);
}

/// F489: a watched share on screen keeps the screen on, in the call, in its
/// window or in fullscreen, whatever its size; not one in a window reduced or
/// covered, or behind a chat; never a webcam.
#[test]
fn only_a_share_on_screen_keeps_it_on() {
    let awake = |scene: &Scene| share_in_sight(&plan(scene));
    let places = [
        ViewerPlace::Call,
        ViewerPlace::Window,
        ViewerPlace::Fullscreen(ViewerOrigin::Call),
        ViewerPlace::Fullscreen(ViewerOrigin::Window),
    ];
    let views = [MainView::Call, MainView::Elsewhere];
    let windows = [
        WindowSeen::Visible,
        WindowSeen::Reduced,
        WindowSeen::Covered,
    ];
    for place in places {
        for main_view in views {
            for seen in windows {
                let mut one = Candidate {
                    place,
                    window: seen,
                    ..share(1)
                };
                let mut scene = scene(&[one, webcam(2, None)]);
                (scene.main_window, scene.main_view) = (seen, main_view);
                let there = place != ViewerPlace::Call || main_view == MainView::Call;
                let expected = there && seen == WindowSeen::Visible;
                assert_eq!(awake(&scene), expected, "{place:?} {main_view:?} {seen:?}");
                one.video = video(1, VideoKind::Webcam);
                scene.videos[0] = one;
                assert!(!awake(&scene), "a webcam");
            }
        }
    }
    assert!(!awake(&scene(&[])));
    // Small beside a large webcam, it is still watched.
    let mut scene = scene(&[share(1), webcam(2, None)]);
    scene.large = Some(video(2, VideoKind::Webcam));
    assert!(awake(&scene));
}

/// F465, F466: two fullscreens on two screens both go on; the one opened over
/// the other on the same screen pauses it.
#[test]
fn two_fullscreens_go_on_unless_one_covers_the_other() {
    let full = |id| Candidate {
        place: ViewerPlace::Fullscreen(ViewerOrigin::Window),
        ..share(id)
    };
    let mut scene = scene(&[full(1), full(2)]);
    assert_eq!(versions(&scene), [FULL, FULL]);
    assert_eq!(heard(&scene), [true, true]);
    scene.videos[0].window = WindowSeen::Covered;
    assert_eq!(versions(&scene), [PAUSED, FULL]);
    assert_eq!(heard(&scene), [false, true]);
}

/// F468: once drawn, the width of a webcam decides, in the call view as in its
/// window; before, its place does. That of a share changes nothing.
#[test]
fn a_webcam_follows_its_size() {
    let (small, large) = (Some(DrawnSize::Small), Some(DrawnSize::Large));
    let cams = [webcam(1, small), webcam(2, large), webcam(3, None)];
    assert_eq!(versions(&scene(&cams)), [LIGHT, FULL, LIGHT]);
    let windows = cams.map(|cam| Candidate {
        place: ViewerPlace::Window,
        ..cam
    });
    assert_eq!(versions(&scene(&windows)), [LIGHT, FULL, FULL]);
    // Over a share (F482), it is small wherever the share is.
    let bubbles = cams.map(|cam| Candidate {
        place: ViewerPlace::Fullscreen(ViewerOrigin::Call),
        frame: Frame::Bubble,
        ..cam
    });
    assert_eq!(versions(&scene(&bubbles)), [LIGHT, LIGHT, LIGHT]);
    let tiny = Candidate {
        size: small,
        ..share(4)
    };
    assert_eq!(versions(&scene(&[tiny])), [FULL]);
}

/// F468: around the threshold, the size only changes once the far side is
/// crossed: no back and forth while resizing.
#[test]
fn the_size_does_not_swing_around_the_threshold() {
    let mut known = None;
    let mut reports = Vec::new();
    let widths = [
        500., 640., 700., 704., 705., 640., 600., 576., 575., 640., 704., 720.,
    ];
    for width in widths {
        if let Some(size) = DrawnSize::crossed(known, width) {
            reports.push((width, size));
            known = Some(size);
        }
    }
    let expected = [
        (500., DrawnSize::Small),
        (705., DrawnSize::Large),
        (575., DrawnSize::Small),
        (720., DrawnSize::Large),
    ];
    assert_eq!(reports, expected);
    // First drawing between the two thresholds: the nearest.
    assert_eq!(DrawnSize::crossed(None, 600.), Some(DrawnSize::Small));
    assert_eq!(DrawnSize::crossed(None, 680.), Some(DrawnSize::Large));
}

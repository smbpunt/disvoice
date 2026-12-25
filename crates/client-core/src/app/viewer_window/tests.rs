//! Tests of the place of the separate windows.

use super::*;

fn rect(x: i32, y: i32, width: u32, height: u32) -> ScreenRect {
    ScreenRect::new(x, y, width, height).unwrap()
}

fn screen(id: &str, bounds: ScreenRect) -> Screen {
    Screen {
        id: id.to_owned(),
        bounds,
    }
}

fn placed(id: &str, bounds: ScreenRect) -> WindowPlacement {
    WindowPlacement {
        screen: id.to_owned(),
        bounds,
    }
}

/// Main 1920 × 1080 screen and a second screen to its right.
fn two_screens() -> (Screen, Vec<Screen>) {
    let main = screen("main", rect(0, 0, 1920, 1080));
    let second = screen("second", rect(1920, 0, 2560, 1440));
    (main.clone(), vec![main, second])
}

/// First opening: at the center of the main screen.
#[test]
fn first_opening_is_centered_on_the_primary_screen() {
    let (main, screens) = two_screens();
    let placement = viewer_window_placement(None, &main, &screens, &[]);
    assert_eq!(placement, placed("main", rect(480, 270, 960, 540)));
}

/// F154: the kept place on the second screen is taken as is.
#[test]
fn a_saved_place_on_a_present_screen_is_kept() {
    let (main, screens) = two_screens();
    let saved = placed("second", rect(2100, 200, 1280, 720));
    assert_eq!(
        viewer_window_placement(Some(&saved), &main, &screens, &[]),
        saved
    );
}

/// F154: the kept screen is unplugged, the window returns to the center of
/// the main screen, with its size.
#[test]
fn a_missing_screen_brings_the_window_to_the_primary_center() {
    let main = screen("main", rect(0, 0, 1920, 1080));
    let saved = placed("second", rect(2100, 200, 1280, 720));
    let placement = viewer_window_placement(Some(&saved), &main, std::slice::from_ref(&main), &[]);
    assert_eq!(placement, placed("main", rect(320, 180, 1280, 720)));
}

/// Screen present but window outside its surface (resolution changed):
/// center of the main screen; size reduced to that of the screen.
#[test]
fn a_window_out_of_its_screen_is_centered() {
    let (main, screens) = two_screens();
    let saved = placed("second", rect(4460, 1400, 3000, 2000));
    let placement = viewer_window_placement(Some(&saved), &main, &screens, &[]);
    assert_eq!(placement, placed("main", rect(0, 0, 1920, 1080)));
    // Sufficiently visible: kept.
    let edge = placed("main", rect(1920 - 64, 1080 - 64, 800, 600));
    assert_eq!(
        viewer_window_placement(Some(&edge), &main, &screens, &[]),
        edge
    );
}

/// Place visible but larger than its screen (resolution lowered):
/// same place, size brought down to that of the screen.
#[test]
fn a_saved_size_never_exceeds_its_screen() {
    let (main, screens) = two_screens();
    let saved = placed("main", rect(100, 50, 2500, 1600));
    let placement = viewer_window_placement(Some(&saved), &main, &screens, &[]);
    assert_eq!(placement, placed("main", rect(100, 50, 1920, 1080)));
}

/// F464: several windows open: each beside the others, on its screen.
#[test]
fn a_window_is_not_opened_over_another() {
    let (main, screens) = two_screens();
    let saved = placed("second", rect(2100, 200, 1280, 720));
    let mut open = Vec::new();
    for step in 0..3 {
        let placement = viewer_window_placement(Some(&saved), &main, &screens, &open);
        let expected = rect(2100 + 32 * step, 200 + 32 * step, 1280, 720);
        assert_eq!(placement, placed("second", expected));
        open.push(placement);
    }
    // Nothing in the way on this screen, or not over it.
    let other = [placed("main", rect(2100, 200, 1280, 720))];
    let placement = viewer_window_placement(Some(&saved), &main, &screens, &other);
    assert_eq!(placement, saved);
    let further = [placed("second", rect(2100, 240, 1280, 720))];
    let placement = viewer_window_placement(Some(&saved), &main, &screens, &further);
    assert_eq!(placement, saved);
}

/// F464: at the bottom of the screen, or as large as it, the shifted
/// window goes back to its corner, still beside the others.
#[test]
fn a_shifted_window_stays_on_its_screen() {
    let (main, screens) = two_screens();
    let low = placed("main", rect(1000, 350, 900, 720));
    let next = |open: &[_]| viewer_window_placement(Some(&low), &main, &screens, open);
    let corner = placed("main", rect(32, 32, 900, 720));
    assert_eq!(next(std::slice::from_ref(&low)), corner);
    let third = next(&[low.clone(), corner]);
    assert_eq!(third, placed("main", rect(64, 64, 900, 720)));
    let whole = placed("main", rect(0, 0, 1920, 1080));
    let mut open: Vec<WindowPlacement> = Vec::new();
    for _ in 0..4 {
        let placement = viewer_window_placement(Some(&whole), &main, &screens, &open);
        let mut others = open.iter();
        assert!(!others.any(|other| other.bounds.over(placement.bounds)));
        open.push(placement);
    }
}

/// F464: a place for each kind of video.
#[test]
fn each_kind_of_video_has_its_place() {
    let mut kept = KeptWindows::default();
    let share = placed("main", rect(0, 0, 1280, 720));
    let webcam = placed("second", rect(2000, 0, 640, 360));
    kept.keep(VideoKind::Share, share.clone());
    assert_eq!(kept.of(VideoKind::Webcam), None);
    kept.keep(VideoKind::Webcam, webcam.clone());
    assert_eq!(kept.of(VideoKind::Share), Some(&share));
    assert_eq!(kept.of(VideoKind::Webcam), Some(&webcam));
}

#[test]
fn an_empty_rectangle_is_refused() {
    assert_eq!(ScreenRect::new(0, 0, 0, 10), None);
    let text = r#"{"screen":"a","bounds":{"x":0,"y":0,"width":0,"height":5}}"#;
    assert!(serde_json::from_str::<WindowPlacement>(text).is_err());
}

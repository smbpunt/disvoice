//! Pictures of real windows, created here: one that answers, one frozen
//! (its thread no longer reads its messages), one closed.

use std::time::{Duration, Instant};

use disvoice_client_core::media::{SourcePicture, SourceTitle, THUMBNAIL_BOX};
use disvoice_protocol::ShareSource;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{SW_MINIMIZE, ShowWindow};

use super::super::patient::Patient;
use super::super::test_window::{Mood, TITLE, TestWindow};
use super::super::{open, sources};
use super::{draw, picture};
use crate::share::ShareError;

/// Is the picture a thumbnail with a red middle?
fn is_red(picture: &SourcePicture) -> bool {
    let SourcePicture::Thumbnail(image) = picture else {
        return false;
    };
    let (width, height) = (image.width() as usize, image.height() as usize);
    let middle = (height / 2 * width + width / 2) * 4;
    image.bgra()[middle..middle + 4] == [0, 0, 255, 255]
}

/// F451, F452: a window is drawn as it is; frozen, it delays the refresh
/// once, for a bounded time, and leaves the others alone.
#[test]
fn a_frozen_window_does_not_prevent_the_others_from_being_drawn() {
    let alive = TestWindow::open(Mood::Alive);
    let frozen = TestWindow::open(Mood::Frozen);
    let drawings = Patient::default();
    for round in 0..3 {
        let start = Instant::now();
        let stuck = picture(&drawings, frozen.key());
        let waited = start.elapsed();
        eprintln!("round {round}: frozen window, {stuck:?} after {waited:?}");
        assert!(waited < Duration::from_secs(5), "{waited:?}");
        // A loaded runner may miss one drawing, not all of them.
        let drawn = (0..5).any(|_| is_red(&picture(&drawings, alive.key())));
        assert!(drawn, "round {round}: the other window is not drawn");
    }
}

/// F452: a closed window has no picture and cannot be opened.
#[test]
fn a_closed_window_is_neither_drawn_nor_opened() {
    let window = TestWindow::open(Mood::Alive);
    let key = window.key();
    drop(window);
    assert_eq!(picture(&Patient::default(), key), SourcePicture::Missing);
    assert!(matches!(
        open(key),
        Err(ShareError::Gone | ShareError::Unavailable(_))
    ));
}

/// F451: a window minimised since it was listed is refused, with its reason.
#[test]
fn a_minimized_window_is_not_opened() {
    let window = TestWindow::open(Mood::Alive);
    // SAFETY: the test's own window, whose thread reads its messages.
    let _ = unsafe { ShowWindow(HWND(window.hwnd as *mut _), SW_MINIMIZE) };
    assert!(matches!(
        open(window.key()),
        Err(ShareError::Minimized | ShareError::Unavailable(_))
    ));
    let picture = picture(&Patient::default(), window.key());
    assert!(!matches!(picture, SourcePicture::Thumbnail(_)));
}

/// F451: Disvoice's own windows are not offered (here, those of the test).
#[test]
fn our_own_windows_are_not_listed() {
    let _window = TestWindow::open(Mood::Alive);
    let ours = SourceTitle::Window(TITLE.into());
    assert!(sources().iter().all(|source| source.title != ours));
}

/// Each screen has a thumbnail within the box, if the desktop is readable.
#[test]
fn screens_are_drawn_within_the_box() {
    let drawings = Patient::default();
    let screens = sources()
        .into_iter()
        .filter(|source| source.kind == ShareSource::Screen);
    for screen in screens {
        match picture(&drawings, screen.key) {
            SourcePicture::Thumbnail(image) => {
                assert!(image.width() <= THUMBNAIL_BOX.0 && image.height() <= THUMBNAIL_BOX.1);
            }
            SourcePicture::Missing => eprintln!("screen not readable here"),
            SourcePicture::Icon(_) => panic!("a screen has no icon"),
        }
    }
}

/// The icon of an executable: that of Explorer, present on every Windows.
#[test]
fn an_executable_gives_its_icon() {
    let path = std::env::var("WINDIR").unwrap() + r"\explorer.exe";
    let icon = draw::icon_of(&path).unwrap();
    let opaque = icon.bgra().as_chunks::<4>().0.iter();
    assert!(opaque.filter(|pixel| pixel[3] == 255).count() > 0);
}

//! End of the shared window (F555), with real windows opened here and no
//! graphics card: only the capture of the images needs one.

mod one_thread;

use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use disvoice_client_core::media::SourceEnd;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    IsWindowVisible, MoveWindow, SW_HIDE, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, ShowWindow,
};

use super::super::com::ComApartment;
use super::super::picker::Target;
use super::super::presence::HIDDEN_FOR;
use super::super::test_window::{Mood, TestWindow};
use super::stop::{Stop, StopReason, stop_order};
use super::watched::Watched;

/// At most, from the end of the window to the stop of the share.
const AT_MOST: Duration = Duration::from_secs(2);

/// Longer than what makes a hidden window over.
const LONG_ENOUGH: Duration = Duration::from_millis(1_600);

pub(super) fn target(window: &TestWindow) -> Target {
    Target::Window {
        hwnd: window.hwnd,
        pid: std::process::id(),
    }
}

/// Follows `window` as a capture does, on its own thread. What is returned
/// says why it ends, and ends it.
fn follow(window: &TestWindow) -> (Receiver<StopReason>, Stop) {
    let target = target(window);
    let (stop, stopped) = stop_order().unwrap();
    let (over, ended) = channel();
    let (ready, started) = channel();
    let asked = stop.clone();
    std::thread::spawn(move || {
        let _com = ComApartment::multithreaded().unwrap();
        let source = Watched::new(&target, stop).unwrap();
        ready.send(()).unwrap();
        let _ = over.send(source.wait(&stopped));
    });
    started.recv_timeout(Duration::from_secs(10)).unwrap();
    (ended, asked)
}

fn show(window: &TestWindow, how: windows::Win32::UI::WindowsAndMessaging::SHOW_WINDOW_CMD) {
    // SAFETY: the test's own window, whose thread reads its messages.
    let _ = unsafe { ShowWindow(HWND(window.hwnd as *mut _), how) };
}

/// F555: the window closes, the share is over within two seconds, and its
/// sharer is told that it closed.
#[test]
fn a_closed_window_ends_the_share_within_two_seconds() {
    let window = TestWindow::open(Mood::Alive);
    let target = target(&window);
    let (ended, _asked) = follow(&window);
    assert!(ended.recv_timeout(LONG_ENOUGH).is_err(), "still open");
    let start = Instant::now();
    drop(window);
    let reason = ended.recv_timeout(AT_MOST).expect("told in time");
    eprintln!("closed window told after {:?}", start.elapsed());
    assert_eq!(reason, StopReason::SourceClosed);
    assert_eq!(reason.told(&target), Some(SourceEnd::Closed));
}

/// F555: the cause found by T228: `Closed` never came, for lack of a dispatcher
/// queue. A screen that is unplugged has no other way to say so.
#[test]
fn the_system_says_by_itself_that_a_window_closed() {
    let _com = ComApartment::multithreaded().unwrap();
    let window = TestWindow::open(Mood::Alive);
    let (stop, stopped) = stop_order().unwrap();
    let _source = Watched::new(&target(&window), stop).unwrap();
    assert_eq!(stopped.wait(Duration::ZERO), None, "still open");
    drop(window);
    // Nobody looks at the window here.
    let said = stopped.wait(AT_MOST).expect("said by the system");
    assert_eq!(said, StopReason::SourceClosed);
}

/// F555: minimised, maximised, moved or resized, or hidden for a moment, a
/// window is still shared.
#[test]
fn a_window_that_only_changes_is_still_shared() {
    let window = TestWindow::open(Mood::Alive);
    let (ended, _asked) = follow(&window);
    for how in [SW_MINIMIZE, SW_RESTORE, SW_MAXIMIZE, SW_RESTORE] {
        show(&window, how);
        assert!(ended.recv_timeout(LONG_ENOUGH).is_err(), "{how:?}");
    }
    let hwnd = HWND(window.hwnd as *mut _);
    // SAFETY: the test's own window, whose thread reads its messages.
    unsafe { MoveWindow(hwnd, 200, 150, 300, 220, true) }.unwrap();
    assert!(ended.recv_timeout(LONG_ENOUGH).is_err(), "moved");
    show(&window, SW_HIDE);
    // SAFETY: accepts any value.
    assert!(!unsafe { IsWindowVisible(hwnd) }.as_bool());
    std::thread::sleep(HIDDEN_FOR / 4);
    show(&window, SW_SHOW);
    assert!(ended.recv_timeout(LONG_ENOUGH).is_err(), "hidden a moment");
}

/// F555: an application that only hides its window, to go on in the
/// notification area, no longer shares it.
#[test]
fn a_window_hidden_for_good_ends_the_share_within_two_seconds() {
    let window = TestWindow::open(Mood::Alive);
    let (ended, _asked) = follow(&window);
    show(&window, SW_HIDE);
    let reason = ended.recv_timeout(AT_MOST).expect("told in time");
    assert_eq!(reason, StopReason::SourceClosed);
}

/// F555: an application that no longer answers has not closed its window, even
/// once the system shows a picture in its place (after five seconds).
#[test]
fn a_frozen_window_is_still_shared() {
    let window = TestWindow::open(Mood::Frozen);
    let (ended, _asked) = follow(&window);
    assert!(ended.recv_timeout(Duration::from_secs(9)).is_err());
}

/// Told from another thread, the capture thread wakes at once: changing the
/// source waits for it.
#[test]
fn a_stop_wakes_the_capture_thread() {
    let (stop, stopped) = stop_order().unwrap();
    let start = Instant::now();
    let teller = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        stop.tell(StopReason::Dropped);
        // Kept until the end: its loss would stop the capture too.
        stop
    });
    let told = stopped.wait(Duration::from_secs(30));
    let taken = start.elapsed();
    assert_eq!(told, Some(StopReason::Dropped));
    assert!(taken < Duration::from_secs(10), "woken after {taken:?}");
    drop(teller.join().unwrap());
}

/// The rest is not a window that closed: nothing is told of a stop that was
/// asked for.
#[test]
fn only_a_window_is_said_closed() {
    let screen = Target::Monitor { handle: 1 };
    let window = Target::Window { hwnd: 1, pid: 1 };
    let interrupted = Some(SourceEnd::Interrupted);
    assert_eq!(StopReason::SourceClosed.told(&screen), interrupted);
    assert_eq!(StopReason::DeviceLost.told(&window), interrupted);
    for asked in [StopReason::Dropped, StopReason::SinkClosed] {
        assert_eq!(asked.told(&window), None);
    }
}

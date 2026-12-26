//! The player in its window: place, keyboard, end.

use std::rc::Rc;
use std::time::Duration;

use disvoice_client_core::player::{
    PlayerControls as _, PlayerFrame, PlayerOrder, PlayerShown, PlayerSurface as _,
};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SendMessageW, WINDOW_EX_STYLE, WM_LBUTTONDOWN, WS_CHILD,
    WS_VISIBLE,
};
use windows::core::{BOOL, w};

use super::super::super::windows_rules::pixels;
use super::super::SystemPlayer;
use super::super::folder::DataFolder;
use super::super::stage::Stage;
use super::super::start::Component;
use super::bench::{Bench, WAIT, pump_until};

const FRAME: PlayerFrame = PlayerFrame {
    x: 100.0,
    y: 50.0,
    width: 640.0,
    height: 360.0,
};

fn bounds(player: &SystemPlayer) -> RECT {
    let mut bounds = RECT::default();
    let browser = player.stage.browser().unwrap();
    // SAFETY: plain reading, on the thread of the web view.
    unsafe { browser.controller.Bounds(&mut bounds) }.unwrap();
    bounds
}

fn is_visible(player: &SystemPlayer) -> bool {
    let mut visible = BOOL::default();
    let browser = player.stage.browser().unwrap();
    // SAFETY: plain reading, on the thread of the web view.
    unsafe { browser.controller.IsVisible(&mut visible) }.unwrap();
    visible.as_bool()
}

fn expected(bench: &Bench, frame: PlayerFrame) -> RECT {
    // SAFETY: a read of our own window.
    let dpi = unsafe { GetDpiForWindow(bench.window()) };
    let place = pixels(frame, dpi).unwrap();
    RECT {
        left: place.left,
        top: place.top,
        right: place.right,
        bottom: place.bottom,
    }
}

/// F530: opens hidden, at the place given before it was there; then follows.
#[test]
fn the_player_takes_its_place_when_the_loop_turns() {
    let mut bench = Bench::new();
    let mut player = bench.open(&Component::without_network()).unwrap();
    // While loading: kept, or lost, never a failure.
    player.order(PlayerOrder::Sample);
    player.place(FRAME);
    bench.wait_for_the_page();
    assert_eq!(bounds(&player), expected(&bench, FRAME));
    assert!(!is_visible(&player));

    let moved = PlayerFrame { x: 20.0, ..FRAME };
    player.place(moved);
    player.show(PlayerShown::Shown);
    // GPUI holds its window until it gives the hand back to the loop.
    assert_eq!(bounds(&player), expected(&bench, FRAME));
    assert!(!is_visible(&player));
    let laid = || bounds(&player) == expected(&bench, moved) && is_visible(&player);
    assert!(pump_until(laid, WAIT));

    player.show(PlayerShown::Hidden);
    assert!(pump_until(|| !is_visible(&player), WAIT));
}

/// The window may go first, as when the client quits.
#[test]
fn a_window_closed_first_takes_the_player_with_it() {
    let mut bench = Bench::new();
    let mut player = bench.open(&Component::without_network()).unwrap();
    bench.wait_for_the_page();
    // SAFETY: our own window, on its thread.
    unsafe { DestroyWindow(bench.window()) }.unwrap();
    assert!(player.stage.browser().is_none());
    player.place(FRAME);
    player.order(PlayerOrder::Play);
    drop(player);
    assert!(pump_until(|| bench.folders().is_empty(), WAIT));
}

/// A click beside the player brings the keyboard back to the client, and a
/// player dropped lets go of the window.
#[test]
fn a_click_beside_the_player_gives_the_keyboard_back() {
    let bench = Bench::new();
    let folder = Rc::new(DataFolder::create(bench.root()).unwrap());
    let stage = Stage::set(bench.window(), bench.link(), bench.browse(), folder).unwrap();
    // SAFETY: windows of ours, on their thread.
    unsafe {
        let look = WS_CHILD | WS_VISIBLE;
        let other: HWND = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("EDIT"),
            w!(""),
            look,
            0,
            0,
            50,
            20,
            Some(bench.window()),
            None,
            None,
            None,
        )
        .unwrap();
        let click = || {
            SendMessageW(
                bench.window(),
                WM_LBUTTONDOWN,
                Some(WPARAM(1)),
                Some(LPARAM(0)),
            )
        };
        let _ = SetFocus(Some(other));
        assert_eq!(GetFocus(), other);
        click();
        assert_eq!(GetFocus(), bench.window());

        stage.drop_player();
        assert!(pump_until(
            || Rc::strong_count(&stage) == 1,
            Duration::from_secs(5)
        ));
        let _ = SetFocus(Some(other));
        click();
        assert_eq!(GetFocus(), other);
    }
}

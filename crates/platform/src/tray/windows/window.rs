//! The icon's thread: its hidden window and the window procedure. The
//! window keeps its state (`state`) in its user data, behind a `RefCell`: a
//! system call that runs the window procedure again (`Shell_NotifyIconW`,
//! the modal menu) finds it in use and leaves it alone.
//!
//! Left click or Enter on the icon: the window comes back. Right click or
//! the menu key: the menu, built from the last one set (`menu`). Refused
//! by the notification area (Explorer not ready at session start), the
//! icon is tried again every two seconds for a minute, and at each
//! `TaskbarCreated`; the client learns when it is in place, or that it
//! gave up. A notification may show as its balloon, without sound; a
//! click on it gives the notification's key back (F346).

use std::cell::RefCell;
use std::sync::mpsc;

use disvoice_client_core::desktop::{TrayAction, TrayEvent, TrayEvents};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{NIN_BALLOONUSERCLICK, NIN_SELECT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetMessageW,
    GetWindowLongPtrW, MSG, PostQuitMessage, RegisterClassW, SetWindowLongPtrW, TranslateMessage,
    WINDOW_STYLE, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW,
};
use windows::core::{PCWSTR, w};

use super::super::notify::{self, IconEvent};
use super::state::{RETRY_TIMER, State, TRAY_MESSAGE};
use super::{Order, Shared, menu};

/// Message that wakes the window for the engine's orders.
pub(super) const ORDER_MESSAGE: u32 = WM_APP + 2;
/// Class of the icon's window.
const TRAY_CLASS: PCWSTR = w!("DisvoiceTray");

// The words of `notify`, tested on every system, are the system's.
const _: () = assert!(
    notify::NIN_SELECT == NIN_SELECT
        && notify::WM_CONTEXTMENU == WM_CONTEXTMENU
        && notify::NIN_BALLOONUSERCLICK == NIN_BALLOONUSERCLICK
);

/// Runs `act` on the window's state: nothing before it is set, after
/// `WM_DESTROY`, or while it is in use further up this thread's stack.
pub(super) fn with_state<R>(window: HWND, act: impl FnOnce(&mut State) -> R) -> Option<R> {
    // SAFETY: the user data is 0 or the `Box<RefCell<State>>` leaked by
    // `run`, read on the window's thread; it is freed by `destroyed`, on
    // this thread, only while no borrow of it is held.
    let cell =
        unsafe { (GetWindowLongPtrW(window, GWLP_USERDATA) as *const RefCell<State>).as_ref() }?;
    let mut state = cell.try_borrow_mut().ok()?;
    Some(act(&mut state))
}

/// Tells the client, on this thread.
pub(super) fn send(window: HWND, event: TrayEvent) {
    with_state(window, |state| (state.events)(event));
}

/// The icon's thread: its window, its icon, its message loop.
pub(super) fn run(events: TrayEvents, orders: mpsc::Receiver<Order>, shared: &Shared) {
    let Some(window) = icon_window() else {
        events(TrayEvent::Available(false));
        return;
    };
    let state = Box::new(RefCell::new(State::new(window, events, orders)));
    // SAFETY: our window; the box is taken back by `destroyed`.
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, Box::into_raw(state) as isize) };
    if shared.opened(window) {
        // SAFETY: our window, on its thread; closing was asked meanwhile.
        let _ = unsafe { DestroyWindow(window) };
        shared.ended();
        return;
    }
    follow_orders(window);
    with_state(window, |state| state.place(window));
    let mut message = MSG::default();
    // SAFETY: this thread's message loop, until `PostQuitMessage` (0) or
    // an error (-1).
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        // SAFETY: a message just received.
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    shared.ended();
}

/// Hidden top-level window that receives the icon's messages.
fn icon_window() -> Option<HWND> {
    // SAFETY: handle of our own executable.
    let instance: HINSTANCE = unsafe { GetModuleHandleW(None) }.ok()?.into();
    let class = WNDCLASSW {
        lpfnWndProc: Some(icon_proc),
        hInstance: instance,
        lpszClassName: TRAY_CLASS,
        ..WNDCLASSW::default()
    };
    // SAFETY: `class` is filled and its name is static. One icon per run:
    // a second registration fails, and the window creation with it.
    unsafe { RegisterClassW(&class) };
    // SAFETY: the class registered above; never shown (no `WS_VISIBLE`),
    // no taskbar button (`WS_EX_TOOLWINDOW`).
    unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            TRAY_CLASS,
            w!("Disvoice"),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
    .ok()
}

/// The icon's window procedure.
unsafe extern "system" fn icon_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        ORDER_MESSAGE => follow_orders(window),
        TRAY_MESSAGE => match notify::decode(wparam.0, lparam.0) {
            IconEvent::Open => send(window, TrayEvent::Action(TrayAction::Open)),
            IconEvent::Menu { x, y } => menu::pop(window, x, y),
            IconEvent::BalloonClicked => {
                with_state(window, State::balloon_clicked);
            }
            IconEvent::Other => {}
        },
        WM_TIMER if wparam.0 == RETRY_TIMER => {
            with_state(window, |state| state.retry(window));
        }
        // Another scale, or another main screen. `TaskbarCreated` follows
        // the first one too: the image is drawn once.
        WM_DPICHANGED | WM_DISPLAYCHANGE => {
            with_state(window, State::rescale);
        }
        WM_CLOSE => {
            // SAFETY: our window, on its thread.
            let _ = unsafe { DestroyWindow(window) };
        }
        WM_DESTROY => destroyed(window),
        other if is_taskbar_created(window, other) => {
            with_state(window, |state| state.place(window));
        }
        // SAFETY: the message is passed on as received.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

fn is_taskbar_created(window: HWND, message: u32) -> bool {
    with_state(window, |state| {
        state.taskbar_created != 0 && state.taskbar_created == message
    })
    .unwrap_or(false)
}

fn follow_orders(window: HWND) {
    with_state(window, |state| {
        while let Ok(order) = state.orders.try_recv() {
            match order {
                Order::Show(voice) => state.show(voice),
                Order::Menu(menu) => state.menu = menu,
                Order::Balloon(balloon) => state.balloon(balloon),
            }
        }
    });
}

/// The window is destroyed: the icon leaves, its state is freed, the
/// thread ends.
fn destroyed(window: HWND) {
    // SAFETY: on the window's thread, the user data is 0 or the box
    // leaked by `run`. It is taken back only if no borrow of it is held up
    // the stack (otherwise left to the process's end), and its slot is
    // cleared first so that it is taken back once.
    let state = unsafe {
        let raw = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut RefCell<State>;
        match raw.as_ref() {
            Some(cell) if cell.try_borrow_mut().is_ok() => {
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                Some(Box::from_raw(raw))
            }
            Some(_) | None => None,
        }
    };
    if let Some(state) = state {
        // Its image is freed with it, once the icon has left.
        state.borrow().remove();
    }
    // SAFETY: ends this thread's message loop.
    unsafe { PostQuitMessage(0) };
}

//! The icon's thread: its hidden window, the icon added and added again,
//! the window procedure. The window keeps its state in its user data,
//! behind a `RefCell`: a system call that runs the window procedure again
//! (`Shell_NotifyIconW`, the modal menu) finds it in use and leaves it
//! alone.
//!
//! Left click or Enter on the icon: the window comes back. Right click or
//! the menu key: the menu, built from the last one set (`menu`). Refused
//! by the notification area (Explorer not ready at session start), the
//! icon is tried again every [`RETRY_EVERY`] ms for a minute, and at each
//! `TaskbarCreated`; the client learns when it is in place, or that it
//! gave up. A notification may show as its balloon, without sound; a
//! click on it gives the notification's key back (F346).

use std::cell::RefCell;
use std::sync::mpsc;

use std::sync::Arc;

use disvoice_client_core::desktop::{
    NotifierEvent, NotifierEvents, TrayAction, TrayEvent, TrayEvents, TrayLook, TrayMenu, TrayVoice,
};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO, NIIF_NOSOUND, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NIN_BALLOONUSERCLICK, NIN_SELECT, NOTIFYICON_VERSION_4,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, DispatchMessageW, GWLP_USERDATA,
    GetMessageW, GetWindowLongPtrW, HICON, KillTimer, MSG, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, SetTimer, SetWindowLongPtrW, TranslateMessage, WINDOW_STYLE, WM_APP,
    WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW,
};
use windows::core::{PCWSTR, w};

use super::super::notify::{self, IconEvent};
use super::super::picture;
use super::{Balloon, Order, Shared, icon, menu};
use crate::notify::copy_utf16;

/// Message that wakes the window for the engine's orders.
pub(super) const ORDER_MESSAGE: u32 = WM_APP + 2;
/// Message the icon sends to its window.
const TRAY_MESSAGE: u32 = WM_APP + 1;
/// Identifier of the icon within its window.
const TRAY_ID: u32 = 1;
/// Class of the icon's window.
const TRAY_CLASS: PCWSTR = w!("DisvoiceTray");
/// Timer that tries the icon again while the notification area refuses it.
const RETRY_TIMER: usize = 1;
/// Period of those tries, in milliseconds.
const RETRY_EVERY: u32 = 2_000;
/// Tries before giving up: a minute.
const RETRIES: u32 = 30;

// The words of `notify`, tested on every system, are the system's.
const _: () = assert!(
    notify::NIN_SELECT == NIN_SELECT
        && notify::WM_CONTEXTMENU == WM_CONTEXTMENU
        && notify::NIN_BALLOONUSERCLICK == NIN_BALLOONUSERCLICK
);

/// What the icon's window keeps, in its user data.
pub(super) struct State {
    data: NOTIFYICONDATAW,
    icon: Option<HICON>,
    pub(super) menu: TrayMenu,
    events: TrayEvents,
    orders: mpsc::Receiver<Order>,
    /// `TaskbarCreated`: Explorer started or restarted; 0 if the system
    /// refused to name it.
    taskbar_created: u32,
    /// Tries left while the notification area refuses the icon; 0 when
    /// none is planned.
    left: u32,
    /// Key of the last balloon, and where its click goes.
    balloon: Option<(String, Arc<NotifierEvents>)>,
}

impl State {
    fn new(window: HWND, events: TrayEvents, orders: mpsc::Receiver<Order>) -> Self {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: TRAY_ID,
            uCallbackMessage: TRAY_MESSAGE,
            ..NOTIFYICONDATAW::default()
        };
        for (slot, unit) in data.szTip.iter_mut().zip("Disvoice".encode_utf16()) {
            *slot = unit;
        }
        let mut state = Self {
            data,
            icon: None,
            menu: TrayMenu { groups: Vec::new() },
            events,
            orders,
            // SAFETY: a static null-terminated name.
            taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
            left: 0,
            balloon: None,
        };
        // Not in place yet: the image goes with the first `NIM_ADD`.
        state.show(TrayLook {
            voice: TrayVoice::OutOfVoice,
            dot: false,
        });
        state
    }

    /// Shows `look`; the previous image is freed once replaced.
    fn show(&mut self, look: TrayLook) {
        let Some(icon) = icon(&picture::tray(look)) else {
            return;
        };
        self.data.hIcon = icon;
        self.data.uFlags = NIF_ICON;
        // SAFETY: `data` is filled, with its size; refused while the icon is
        // not in place, which then takes this image when added.
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data) };
        if let Some(old) = self.icon.replace(icon) {
            // SAFETY: an icon of ours, no longer shown nor in `data`.
            let _ = unsafe { DestroyIcon(old) };
        }
    }

    /// Shows a notification as the icon's balloon, without sound (F347);
    /// refused while the icon is not in place.
    fn balloon(&mut self, balloon: Balloon) {
        self.data.uFlags = NIF_INFO;
        self.data.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND;
        copy_utf16(&mut self.data.szInfoTitle, &balloon.title);
        copy_utf16(&mut self.data.szInfo, &balloon.text);
        // SAFETY: `data` is filled, with its size.
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data) };
        self.balloon = Some((balloon.key, balloon.events));
    }

    /// A click on the last balloon: its key goes to the client.
    fn balloon_clicked(&mut self) {
        if let Some((key, events)) = self.balloon.take() {
            events(NotifierEvent::Clicked(key));
        }
    }

    /// Adds the icon, at launch and at each `TaskbarCreated`; refused, it
    /// is tried again every [`RETRY_EVERY`] ms.
    fn place(&mut self, window: HWND) {
        if self.add() {
            self.placed(window);
        } else if self.left == 0 {
            self.left = RETRIES;
            // SAFETY: our window, on its thread; the timer ends with it.
            unsafe { SetTimer(Some(window), RETRY_TIMER, RETRY_EVERY, None) };
        }
    }

    /// One more try; the last one refused, the client is told.
    fn retry(&mut self, window: HWND) {
        if self.left == 0 {
            return;
        }
        if self.add() {
            self.placed(window);
            return;
        }
        self.left -= 1;
        if self.left == 0 {
            // SAFETY: the timer set by `place` on our window.
            let _ = unsafe { KillTimer(Some(window), RETRY_TIMER) };
            (self.events)(TrayEvent::Available(false));
        }
    }

    fn placed(&mut self, window: HWND) {
        if self.left > 0 {
            self.left = 0;
            // SAFETY: the timer set by `place` on our window.
            let _ = unsafe { KillTimer(Some(window), RETRY_TIMER) };
        }
        (self.events)(TrayEvent::Available(true));
    }

    fn add(&mut self) -> bool {
        // An icon still there (`TaskbarCreated` also follows a change of
        // scale) is taken away first; none, the call fails, nothing more.
        // SAFETY: `data` is filled, with its size.
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data) };
        // `NIF_SHOWTIP`: version 4 shows the tip only when asked.
        self.data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        // SAFETY: as above.
        if !unsafe { Shell_NotifyIconW(NIM_ADD, &self.data) }.as_bool() {
            return false;
        }
        // Version 4: the event in the low word of `lParam`, the menu's
        // anchor in `wParam` (`notify`).
        self.data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        // SAFETY: as above.
        let _ = unsafe { Shell_NotifyIconW(NIM_SETVERSION, &self.data) };
        true
    }
}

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
                Order::Show(look) => state.show(look),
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
        let state = state.into_inner();
        // SAFETY: the icon added by `place`; not in place, the call fails.
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &state.data) };
        if let Some(icon) = state.icon {
            // SAFETY: an icon of ours, no longer shown.
            let _ = unsafe { DestroyIcon(icon) };
        }
    }
    // SAFETY: ends this thread's message loop.
    unsafe { PostQuitMessage(0) };
}

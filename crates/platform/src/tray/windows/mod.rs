//! The icon of the notification area (T116): `Shell_NotifyIconW`
//! version 4, owned by a thread of its own with a hidden top-level window
//! (`window`). Not a message-only window (`HWND_MESSAGE`): those miss the
//! `TaskbarCreated` broadcast sent when Explorer starts or restarts, after
//! which the icon is added again. The engine's orders arrive by a channel,
//! the window woken by a posted message.
//!
//! Nothing here waits on the icon's thread, but the end: the icon is taken
//! away with its window (`NIM_DELETE`) and the thread waited for, at most
//! [`CLOSE_WAIT`], so that no icon is left behind in the notification area
//! when the process ends.

mod menu;
mod window;

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use disvoice_client_core::desktop::{TrayEvents, TrayIcon, TrayLook, TrayMenu};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{CreateIcon, HICON, PostMessageW, WM_CLOSE};

use super::picture::{Picture, SIDE};

/// Longest wait for the icon's thread when it closes.
const CLOSE_WAIT: Duration = Duration::from_millis(500);

/// An order of the engine.
enum Order {
    Show(TrayLook),
    Menu(TrayMenu),
}

/// An `HICON` drawn from `picture`; `None` if the system refuses.
pub(crate) fn icon(picture: &Picture) -> Option<HICON> {
    let colours = picture.bytes();
    // Opaque mask: the alpha of the colours gives the transparency.
    let mask = [0u8; SIDE * SIDE / 8];
    let side = SIDE as i32;
    // SAFETY: `colours` holds `SIDE` × `SIDE` 32-bit pixels, top row first,
    // and `mask` one bit per pixel, as `CreateIcon` reads them.
    unsafe { CreateIcon(None, side, side, 1, 32, mask.as_ptr(), colours.as_ptr()) }.ok()
}

/// What the engine's handle, the interface's link and the icon's thread
/// share.
pub(crate) struct Shared {
    /// The icon's window as a number (`HWND` is not `Send`); 0 before it
    /// exists and once its thread has ended.
    window: AtomicIsize,
    /// Closing asked: read by the thread once its window exists.
    closing: AtomicBool,
    /// Disconnected when the thread ends.
    done: Mutex<mpsc::Receiver<()>>,
}

impl Shared {
    /// Posts `message` to the icon's window, if it exists; never waits.
    fn post(&self, message: u32) {
        let window = self.window.load(Ordering::SeqCst);
        if window == 0 {
            return;
        }
        // SAFETY: `window` is the icon's window, set by its thread once
        // created and cleared when the thread ends; a window destroyed in
        // between makes the post fail, nothing more.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(window as *mut c_void)),
                message,
                WPARAM(0),
                LPARAM(0),
            )
        };
    }

    /// The thread's window exists; whether closing was asked before.
    fn opened(&self, window: HWND) -> bool {
        self.window.store(window.0 as isize, Ordering::SeqCst);
        self.closing.load(Ordering::SeqCst)
    }

    /// The thread's window is gone.
    fn ended(&self) {
        self.window.store(0, Ordering::SeqCst);
    }

    /// Takes the icon away with its window, and waits for the thread, at
    /// most [`CLOSE_WAIT`]. Again, nothing more.
    pub(crate) fn close(&self) {
        self.closing.store(true, Ordering::SeqCst);
        self.post(WM_CLOSE);
        if let Ok(done) = self.done.lock() {
            // Disconnected once the thread has ended; past the wait, the
            // process goes on without it.
            let _ = done.recv_timeout(CLOSE_WAIT);
        }
    }
}

/// The handle of the engine on the icon's thread.
pub(super) struct WindowsTray {
    orders: mpsc::Sender<Order>,
    shared: Arc<Shared>,
    /// The thread started: the icon is expected until it says otherwise.
    started: bool,
}

impl WindowsTray {
    /// Starts the icon's thread without waiting for it: the orders wait in
    /// their channel until its window exists.
    pub(super) fn open(events: TrayEvents) -> Self {
        let (orders, received) = mpsc::channel();
        let (finished, done) = mpsc::channel::<()>();
        let shared = Arc::new(Shared {
            window: AtomicIsize::new(0),
            closing: AtomicBool::new(false),
            done: Mutex::new(done),
        });
        let thread_shared = Arc::clone(&shared);
        let started = std::thread::Builder::new()
            .name("disvoice-tray".into())
            .spawn(move || {
                // Dropped when the thread ends, whatever happens.
                let _finished = finished;
                window::run(events, received, &thread_shared);
            });
        if let Err(error) = &started {
            tracing::warn!("notification area icon not started: {error}");
        }
        Self {
            orders,
            shared,
            started: started.is_ok(),
        }
    }

    /// The interface's link to the icon.
    pub(super) fn shared(&self) -> Arc<Shared> {
        Arc::clone(&self.shared)
    }

    fn send(&self, order: Order) {
        if self.orders.send(order).is_ok() {
            self.shared.post(window::ORDER_MESSAGE);
        }
    }
}

impl TrayIcon for WindowsTray {
    /// The notification area is expected; refused for good, the thread
    /// says so (`TrayEvent::Available`).
    fn available(&self) -> bool {
        self.started
    }

    fn show(&mut self, look: TrayLook) {
        self.send(Order::Show(look));
    }

    fn set_menu(&mut self, menu: &TrayMenu) {
        self.send(Order::Menu(menu.clone()));
    }
}

impl Drop for WindowsTray {
    /// The icon leaves the notification area with its window and thread.
    fn drop(&mut self) {
        self.shared.close();
    }
}

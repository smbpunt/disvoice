//! The overlay of the window's taskbar button (T116):
//! `ITaskbarList3::SetOverlayIcon` with a drawn picture, from a thread of
//! its own joined to a single-threaded apartment. Nothing reads an overlay
//! back, and it only holds once the button exists: it is set again a
//! moment after the window is known or shown again.

use std::ffi::c_void;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use disvoice_client_core::desktop::{AppBadge, Badge};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::UI::Shell::{ITaskbarList3, TaskbarList};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};
use windows::core::PCWSTR;

use crate::tray::picture;
use crate::tray::windows::icon;

/// Delay after which the overlay is set again, the button being created.
const AGAIN: Duration = Duration::from_millis(500);

/// An order for the badge's thread.
pub(super) enum Order {
    /// The main window, as a number (`HWND` is not `Send`).
    Window(isize),
    /// The badge to show.
    Show(Badge),
    /// The window is shown again: its button is new.
    Again,
}

/// The engine's handle on the badge's thread.
pub(super) struct TaskbarBadge {
    orders: mpsc::Sender<Order>,
}

impl TaskbarBadge {
    /// Starts the badge's thread; the sender is also the main window's.
    pub(super) fn open() -> Option<(Self, mpsc::Sender<Order>)> {
        let (orders, received) = mpsc::channel();
        std::thread::Builder::new()
            .name("disvoice-badge".into())
            .spawn(move || run(&received))
            .ok()?;
        Some((
            Self {
                orders: orders.clone(),
            },
            orders,
        ))
    }
}

impl AppBadge for TaskbarBadge {
    fn show(&mut self, badge: Badge) {
        let _ = self.orders.send(Order::Show(badge));
    }
}

/// What the thread shows, and on which window.
struct Overlay {
    list: ITaskbarList3,
    window: Option<isize>,
    badge: Badge,
    icon: Option<HICON>,
}

impl Overlay {
    fn apply(&mut self) {
        let Some(window) = self.window else {
            return;
        };
        let icon = picture::badge(self.badge).and_then(|picture| icon(&picture));
        let description: Vec<u16> = self
            .badge
            .label()
            .unwrap_or_default()
            .encode_utf16()
            .chain(Some(0))
            .collect();
        // SAFETY: the main window, alive while the client runs; a null icon
        // removes the overlay; `description` is null-terminated and outlives
        // the call.
        let _ = unsafe {
            self.list.SetOverlayIcon(
                HWND(window as *mut c_void),
                icon.unwrap_or_default(),
                PCWSTR(description.as_ptr()),
            )
        };
        if let Some(old) = std::mem::replace(&mut self.icon, icon) {
            // SAFETY: our icon, replaced by the taskbar's copy.
            let _ = unsafe { DestroyIcon(old) };
        }
    }
}

/// The badge's thread, until every sender is dropped.
fn run(orders: &mpsc::Receiver<Order>) {
    // SAFETY: this new thread joins a single-threaded apartment, left at
    // the end.
    if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
        return;
    }
    // SAFETY: the shell's taskbar object, in process.
    let created: windows::core::Result<ITaskbarList3> =
        unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER) };
    if let Ok(list) = created {
        // SAFETY: `list` is a valid `ITaskbarList3`.
        if unsafe { list.HrInit() }.is_ok() {
            follow(
                Overlay {
                    list,
                    window: None,
                    badge: Badge::Nothing,
                    icon: None,
                },
                orders,
            );
        }
    }
    // SAFETY: pairs the `CoInitializeEx` above, every object released.
    unsafe { CoUninitialize() };
}

fn follow(mut overlay: Overlay, orders: &mpsc::Receiver<Order>) {
    let mut again: Option<Instant> = None;
    loop {
        let order = match again {
            Some(at) => orders.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => orders.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match order {
            Ok(Order::Window(window)) => {
                overlay.window = Some(window);
                overlay.apply();
                again = Some(Instant::now() + AGAIN);
            }
            Ok(Order::Show(badge)) => {
                overlay.badge = badge;
                overlay.apply();
            }
            Ok(Order::Again) => {
                overlay.apply();
                again = Some(Instant::now() + AGAIN);
            }
            Err(RecvTimeoutError::Timeout) => {
                overlay.apply();
                again = None;
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    if let Some(icon) = overlay.icon.take() {
        // SAFETY: our last icon.
        let _ = unsafe { DestroyIcon(icon) };
    }
}

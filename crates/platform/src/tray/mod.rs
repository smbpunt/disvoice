//! The icon near the clock (F351, F352): menu bar on macOS, notification
//! area on Windows. Its image says my voice state, drawn by `picture` for
//! both; a click brings the window back, a right click opens its menu.
//!
//! - macOS: `NSStatusItem` with an image of ours, a target class of our
//!   own for the left and right click, `NSMenu` popped up under the icon.
//!   Main thread only: the engine's orders go through the main queue.
//! - Windows: `Shell_NotifyIconW` (version 4) owned by a thread of its
//!   own, with a hidden top-level window that receives the clicks and
//!   `TaskbarCreated` (Explorer started or restarted: the icon is added
//!   again). Not in place at launch (Explorer not ready at session start),
//!   it is tried again; the client learns when it arrives, or that it gave
//!   up. The menu is built at each right click.
//! - Other systems, or an icon the system refused: none; the close button
//!   then quits (F350).

#[cfg(any(windows, test))]
pub(crate) mod badge;
#[cfg(any(windows, target_os = "macos", test))]
mod canvas;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(windows, test))]
mod notify;
#[cfg(any(windows, target_os = "macos", test))]
mod picture;
#[cfg(not(windows))]
mod unavailable;
#[cfg(windows)]
pub(crate) mod windows;

use disvoice_client_core::desktop::{TrayEvents, TrayIcon};

/// What the interface keeps of the icon, to take it away itself when the
/// client ends without the engine having let go of it (F356): on Windows,
/// an icon left behind stays in the notification area until the pointer
/// passes over it. Elsewhere, the icon leaves with the process.
#[derive(Clone, Default)]
pub struct TrayLink {
    #[cfg(windows)]
    shared: Option<std::sync::Arc<windows::Shared>>,
}

impl TrayLink {
    /// Takes the icon away, waiting a little for the system; nothing if it
    /// is already gone.
    pub fn close(&self) {
        #[cfg(windows)]
        if let Some(shared) = &self.shared {
            shared.close();
        }
    }

    /// Notifications as balloons of this icon (fallback of the toasts).
    #[cfg(windows)]
    pub(crate) fn balloons(
        &self,
        events: disvoice_client_core::desktop::NotifierEvents,
    ) -> windows::Balloons {
        windows::Balloons::new(self.shared.clone(), events)
    }
}

/// The icon of this system and the interface's link to it; its events go
/// to `events`, on the system's thread (main thread on macOS, the icon's
/// thread on Windows). To call on the main thread: elsewhere, or if the
/// system refuses, an icon that says it is unavailable.
pub fn open(events: TrayEvents) -> (Box<dyn TrayIcon>, TrayLink) {
    #[cfg(windows)]
    {
        let tray = windows::WindowsTray::open(events);
        let link = TrayLink {
            shared: Some(tray.shared()),
        };
        (Box::new(tray), link)
    }
    #[cfg(not(windows))]
    {
        #[cfg(target_os = "macos")]
        if let Some(tray) = macos::MacTray::open(events) {
            return (Box::new(tray), TrayLink::default());
        }
        #[cfg(not(target_os = "macos"))]
        drop(events);
        (Box::new(unavailable::Unavailable), TrayLink::default())
    }
}

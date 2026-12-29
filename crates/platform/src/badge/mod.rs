//! The badge of the application (F354): on the Dock icon under macOS
//! (`NSDockTile` label, written as is), on the taskbar button under
//! Windows (`ITaskbarList3::SetOverlayIcon`, a drawn picture, from a thread
//! of its own). Elsewhere, none.
//!
//! Under Windows the button only exists while the window is shown or
//! minimized: hidden, nothing shows the unreads (the icon near the clock no
//! longer does). The overlay is set again each time the window comes back.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(target_os = "macos"))]
mod unavailable;
#[cfg(windows)]
mod windows;

use disvoice_client_core::desktop::AppBadge;

/// What the main window gives the badge: under Windows, its button.
#[derive(Clone)]
pub struct BadgeLink {
    #[cfg(windows)]
    orders: Option<std::sync::mpsc::Sender<windows::Order>>,
}

impl BadgeLink {
    /// The window's `HWND`, known once open.
    #[cfg(windows)]
    pub(crate) fn attach(&self, window: isize) {
        self.send(windows::Order::Window(window));
    }

    /// The window is shown again: its new button gets the badge back.
    pub(crate) fn shown(&self) {
        #[cfg(windows)]
        self.send(windows::Order::Again);
    }

    #[cfg(windows)]
    fn send(&self, order: windows::Order) {
        if let Some(orders) = &self.orders {
            let _ = orders.send(order);
        }
    }
}

/// The badge of this system, and what the main window must give it.
pub fn open() -> (Box<dyn AppBadge>, BadgeLink) {
    #[cfg(target_os = "macos")]
    {
        (Box::new(macos::DockBadge), BadgeLink {})
    }
    #[cfg(windows)]
    {
        match windows::TaskbarBadge::open() {
            Some((badge, orders)) => (
                Box::new(badge),
                BadgeLink {
                    orders: Some(orders),
                },
            ),
            None => (
                Box::new(unavailable::Unavailable),
                BadgeLink { orders: None },
            ),
        }
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        (Box::new(unavailable::Unavailable), BadgeLink {})
    }
}

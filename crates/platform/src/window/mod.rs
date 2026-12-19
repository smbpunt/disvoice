//! The main window (F350, F353): hidden by the close button, brought back
//! by the one reopening path of the client, at its place and on its
//! screen. On macOS, also the move by the drawn title bar (`drag`).
//!
//! - macOS: `orderOut:` and `makeKeyAndOrderFront:` on the `NSWindow`
//!   behind GPUI's view (T116: 20 times out of 20 at the same place). The
//!   application itself is brought forward by GPUI (`cx.activate`).
//! - Windows: hidden (`SW_HIDE`), or minimized as the fallback, chosen by
//!   [`HIDING`]; brought back by `SW_RESTORE` or `SW_SHOW`, then put in the
//!   foreground.
//! - Other systems: nothing to hide; the close button quits there.

#[cfg(target_os = "macos")]
mod drag;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

use raw_window_handle::HasWindowHandle;

#[cfg(target_os = "macos")]
pub use drag::WindowDrag;

use crate::badge::BadgeLink;

/// How the window leaves the screen under Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hiding {
    /// Hidden: no taskbar button left, the icon near the clock only.
    Hide,
    /// Minimized: the taskbar button stays, with its badge.
    Minimize,
}

/// Under Windows, the window is hidden; the minimized window is the
/// fallback, if the hand trials show the hidden one does not come back at
/// its place or in front (T116.6).
pub const HIDING: Hiding = Hiding::Hide;

/// The main window, as the system knows it. Used on the main thread only.
pub struct MainWindow {
    #[cfg(target_os = "macos")]
    native: macos::Native,
    #[cfg(windows)]
    native: windows::Native,
    badge: BadgeLink,
}

impl MainWindow {
    /// The window behind GPUI's `window`; `None` on another system, off the
    /// main thread on macOS, or for a handle of another kind. The badge
    /// learns its window.
    pub fn of(window: &impl HasWindowHandle, badge: BadgeLink) -> Option<Self> {
        let handle = window.window_handle().ok()?.as_raw();
        #[cfg(target_os = "macos")]
        {
            macos::Native::of(handle).map(|native| Self { native, badge })
        }
        #[cfg(windows)]
        {
            let native = windows::Native::of(handle)?;
            badge.attach(native.id());
            Some(Self { native, badge })
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        {
            let _ = (handle, badge);
            None
        }
    }

    /// Takes the window off the screen; the client keeps running (F350).
    pub fn hide(&self) {
        #[cfg(any(target_os = "macos", windows))]
        self.native.hide();
    }

    /// Brings the window back in front, at its place (F353). The caller
    /// brings the application forward first and redraws after.
    pub fn reopen(&self) {
        #[cfg(any(target_os = "macos", windows))]
        self.native.reopen();
        self.badge.shown();
    }
}

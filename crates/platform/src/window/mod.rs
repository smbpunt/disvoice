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
//!
//! Also where the mouse is over a window ([`SystemWindow::pointer`], F528), which
//! the web component of the player hides from GPUI; it needs no permission, and
//! nothing is read of a click or a key.
//!
//! Also what the system shows of every window of Disvoice ([`look`], F465,
//! F467). Only our own windows are asked about, never those of other
//! applications, nor a title: nothing here needs "Screen Recording" on
//! macOS. The decision is a pure function of `disvoice-client-core`.

#[cfg(target_os = "macos")]
mod drag;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

use disvoice_client_core::desktop::WindowLook;
use disvoice_client_core::player::PointerSeen;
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

/// A window of Disvoice, main or of a video, whose state is read. Used on the
/// main thread only.
pub struct SystemWindow {
    #[cfg(target_os = "macos")]
    native: macos::Native,
    #[cfg(windows)]
    native: windows::Native,
}

impl SystemWindow {
    /// The window behind GPUI's `window`; `None` on another system, off the
    /// main thread on macOS, or for a handle of another kind.
    pub fn of(window: &impl HasWindowHandle) -> Option<Self> {
        let handle = window.window_handle().ok()?.as_raw();
        #[cfg(target_os = "macos")]
        {
            macos::Native::of(handle).map(|native| Self { native })
        }
        #[cfg(windows)]
        {
            windows::Native::of(handle).map(|native| Self { native })
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        {
            let _ = handle;
            None
        }
    }
}

impl SystemWindow {
    /// Title bar the system draws: dark, or as it draws it by itself: light
    /// under Windows, by its own setting on macOS. To be called outside a GPUI
    /// update: AppKit tells GPUI's view of the change at once, which then
    /// borrows the application.
    pub fn set_dark_frame(&self, dark: bool) {
        #[cfg(any(target_os = "macos", windows))]
        self.native.set_dark_frame(dark);
        #[cfg(not(any(target_os = "macos", windows)))]
        let _ = dark;
    }
}

impl SystemWindow {
    /// Where the mouse is, over the screens and in this window (F528). Reads
    /// the state of now, cheap enough for ten times a second; `None`, the
    /// system does not say.
    pub fn pointer(&self) -> Option<PointerSeen> {
        #[cfg(any(target_os = "macos", windows))]
        {
            self.native.pointer()
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        None
    }
}

/// What the system shows of these windows, in the same order; to be given all
/// the open ones, since one may cover another. Reads the state of now: cheap
/// enough to be called ten times a second. `None` while nothing can be said of
/// them: off the main thread or, on macOS, screen locked or asleep.
pub fn look(windows: &[&SystemWindow]) -> Option<Vec<WindowLook>> {
    #[cfg(any(target_os = "macos", windows))]
    {
        let windows: Vec<_> = windows.iter().map(|window| &window.native).collect();
        #[cfg(target_os = "macos")]
        let (facts, spaces) = macos::read(&windows)?;
        #[cfg(windows)]
        let (facts, spaces) = windows::read(&windows);
        Some(disvoice_client_core::desktop::look(&facts, spaces))
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    Some(vec![WindowLook::default(); windows.len()])
}

#[cfg(test)]
mod tests {
    /// F449, F465: the state of the windows never needs "Screen Recording" on
    /// macOS: neither the list of the windows of the session, nor a title.
    #[test]
    fn nothing_here_asks_for_the_screen_recording_permission() {
        let code = |source: &str| {
            let lines = source.lines();
            let lines = lines.filter(|line| !line.trim_start().starts_with("//"));
            lines.collect::<Vec<_>>().join("\n")
        };
        let macos = code(include_str!("macos.rs"));
        for asks in [
            "CGWindow",
            "CGDisplay",
            "SCShareable",
            "title",
            "windowNumber",
        ] {
            assert!(!macos.contains(asks), "{asks}");
        }
    }
}

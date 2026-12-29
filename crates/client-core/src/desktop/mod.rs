//! The desktop system the client runs on.
//!
//! - The rules that differ from one system to the other: what the window's
//!   title bar covers (F268), how a downloaded file is shown in the
//!   system's file browser (F269). The rules take [`DesktopSystem`] as a
//!   value, so that each system's is tested on any.
//! - The contracts of the system's desktop integration (F129 extended):
//!   the icon near the clock and its menu ([`TrayIcon`], F351, F352), the
//!   Dock or taskbar badge ([`AppBadge`], F354), the launch at session
//!   start ([`Autostart`], F355), the notifications ([`Notifier`], F341),
//!   the system's "Do not disturb" mode ([`QuietHours`], F344), the
//!   screen kept on ([`ScreenAwake`], F489) and the request for fewer
//!   animations ([`MotionSetting`], F497). Each system's implementation
//!   lives in `disvoice-platform`, a test one here; the rules that decide
//!   what they show are pure functions of the application model.
//! - What can be seen of the windows of Disvoice, from what the system says
//!   of them ([`look`], F465, F467).

mod autostart;
mod awake;
mod badge;
#[cfg(all(test, feature = "share"))]
pub(crate) mod fake;
mod motion;
mod notifier;
mod quiet;
mod tray;
mod window;

pub use autostart::{Autostart, AutostartError, LaunchOrigin};
pub use awake::ScreenAwake;
pub use badge::{AppBadge, Badge};
pub use motion::{MotionPreference, MotionSetting};
pub use notifier::{Authorization, Notifier, NotifierEvent, NotifierEvents, SystemNotification};
pub use quiet::{QuietHours, QuietMode};
pub use tray::{
    TrayAction, TrayEntry, TrayEvent, TrayEvents, TrayIcon, TrayLook, TrayMenu, TrayVoice,
};
pub use window::{
    PointerSeen, ScreenSpaces, WindowArea, WindowFacts, WindowLook, WindowPresence, WindowSeen,
    look,
};

/// Desktop system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DesktopSystem {
    /// macOS: system buttons at the top left, Finder.
    MacOs,
    /// Windows: window buttons at the top right, File Explorer.
    Windows,
    /// Any other (Linux): native title bar, the desktop's file manager.
    Other,
}

impl DesktopSystem {
    /// The system this client was built for.
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Other
        }
    }
}

//! The main window and the desktop integration (F324, F350, F352, F355).

use crate::desktop::TrayAction;

/// Action on the window or on the settings of the "Appearance" tab that
/// touch the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DesktopIntent {
    /// The main window is in the foreground (`true`: shown and active) or
    /// not (hidden, minimized, or another window active), given by the
    /// interface when the window opens and at each change. A place is
    /// marked read only in the foreground (F324).
    Foreground(bool),
    /// "The close button minimizes to the notification area" (F350).
    ToggleCloseToTray,
    /// "Launch Disvoice at session start" (F355).
    ToggleAutostart,
    /// "Start minimized" (F355).
    ToggleStartMinimized,
    /// The icon near the clock is in place (`true`) or gone, as the
    /// system says after launch (F350).
    TrayAvailable(bool),
    /// An entry of the icon's menu (F352): it does what its button does,
    /// whatever is open in the window, which may be hidden.
    Tray(TrayAction),
}

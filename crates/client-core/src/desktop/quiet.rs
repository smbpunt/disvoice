//! The "Do not disturb" mode of the system (F344, F349): Focus assist or
//! "Do not disturb" on Windows. While it is on, and while the box of the
//! "Notifications" tab is ticked, no message sound plays; the
//! notification itself is left to the system, which holds it back.

/// The system's "Do not disturb" mode, as last read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum QuietMode {
    /// Off, or unreadable: message sounds play as usual.
    #[default]
    Inactive,
    /// On: the system holds back the notifications.
    Active,
}

/// Reading of the system's "Do not disturb" mode. Its reading may wait
/// on the system: the engine reads it outside its tasks.
pub trait QuietHours: Send + Sync {
    /// Whether the client can read the mode on this system: without it,
    /// the box of the tab is greyed (F349).
    fn available(&self) -> bool;

    /// The mode now; [`QuietMode::Inactive`] when the reading fails.
    fn read(&self) -> QuietMode;
}

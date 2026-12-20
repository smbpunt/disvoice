//! Actions of the "Storage" tab of the admin menu and of a channel's
//! retention (F255 to F260). Every deletion goes through a preview of
//! what leaves, then a confirmation; the server remains the sole judge.

use disvoice_protocol::{ChannelId, FileId, Retention};

/// Cleanup chosen in the "Storage" tab (F256).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CleanupChoice {
    /// Every message of the channel, pinned included, and their files.
    ChannelMessages(ChannelId),
    /// The files of the channel; messages with text stay.
    ChannelFiles(ChannelId),
    /// The files older than the days typed in
    /// [`Field::CleanupDays`](super::Field::CleanupDays), on the whole server.
    OlderThan,
    /// One file of the list of the largest.
    File(FileId),
    /// The direct messages older than the days typed in
    /// [`Field::CleanupDirectDays`](super::Field::CleanupDirectDays),
    /// pinned spared (F370).
    DirectOlderThan,
}

/// Action on the storage of the server whose admin menu is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StorageIntent {
    /// Shows the "Storage" tab and reads its figures.
    Open,
    /// "Refresh": reads the figures again (F255).
    Refresh,
    /// Asks what this cleanup would remove, shown before any
    /// confirmation (F256).
    Plan(CleanupChoice),
    /// Confirms the cleanup or the retention shown; a preview grown old
    /// is asked again instead.
    Confirm,
    /// Opens the retention choice of a channel (F258).
    EditRetention(ChannelId),
    /// Files kept, in the retention choice.
    KeepFiles(Retention),
    /// Messages kept, in the retention choice.
    KeepMessages(Retention),
    /// Applies the retention chosen; what a shorter one removes at once
    /// is shown first.
    ApplyRetention,
    /// Saves the maximum size of a file and the quotas typed (F259).
    SaveLimits,
    /// "View storage" of the alert banner (F260): opens the tab on the
    /// displayed server.
    OpenFromAlert,
    /// Closes the alert banner of the displayed server: hidden 7 days
    /// unless the threshold changes (F267).
    CloseAlert,
}

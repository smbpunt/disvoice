//! Actions on a screen share in progress (F124): "Stop" on one's own and on
//! another's. What to share is chosen in the launcher
//! ([`LauncherIntent`](super::LauncherIntent)).

use disvoice_protocol::UserId;

/// User action on a screen share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShareIntent {
    /// "Stop": stops one's own share (F124).
    Stop,
    /// Stops someone else's share, for an admin (F124).
    StopOther(UserId),
}

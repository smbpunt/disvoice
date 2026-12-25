//! Actions on one's own screen share (F117–F124), and "Stop" on another's.

use disvoice_protocol::UserId;

/// User action on the outgoing screen share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShareIntent {
    /// "Share": opens the source picker (F117).
    Open,
    /// Picker drawn by the client: shares the source at this place
    /// of the displayed list.
    Pick(usize),
    /// System picker (macOS): opens it, once the quality is chosen.
    OpenSystemPicker,
    /// Toggles the resolution between 1080p and "Source" (F121).
    ToggleDefinition,
    /// Toggles the pace between 30 frames per second and "Smooth" (F121).
    ToggleSmoothness,
    /// Closes the picker without sharing.
    CancelPicker,
    /// "Stop": stops one's own share (F124).
    Stop,
    /// Stops someone else's share, for an admin (F124).
    StopOther(UserId),
}

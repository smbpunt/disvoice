//! Screen share actions (F117–F124).

use disvoice_protocol::UserId;

/// User action on screen share.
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
    /// "Watch" this share; replaces the one being watched (F120).
    Watch(UserId),
    /// Ne regarde plus rien.
    StopWatching,
    /// Stops someone else's share, for an admin (F124).
    StopOther(UserId),
    /// Switches the watched share to full screen, or back.
    ToggleFullscreen,
    /// Leaves full screen (Escape, window closed): back to the
    /// call view or to the share window.
    ExitFullscreen,
    /// "Open in a window": the watched share goes into its
    /// separate window (F154).
    OpenWindow,
    /// "Bring back", or share window closed by the system: the
    /// share returns to the call view, still watched (F154, F185).
    BringBack,
}

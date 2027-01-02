//! Actions on the launcher (F448 to F455): where one's own screen, a window or
//! one's webcam is chosen, seen, then shared.

use disvoice_protocol::{ShareSource, WebcamDefinition};

use crate::media::{Definition, Smoothness, SourceKey};

/// Tab of the launcher, one kind of source each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LauncherTab {
    /// "Screens".
    Screens,
    /// "Applications": the windows.
    Windows,
    /// "Cameras".
    Cameras,
}

impl LauncherTab {
    /// The tabs, in the order they are shown.
    pub const ALL: [Self; 3] = [Self::Screens, Self::Windows, Self::Cameras];

    /// The tab of a kind of share.
    pub(crate) fn of(source: ShareSource) -> Self {
        match source {
            ShareSource::Screen | ShareSource::Unknown => Self::Screens,
            ShareSource::Window => Self::Windows,
        }
    }

    /// What a share of this tab is announced as; none for a camera.
    pub fn source(self) -> Option<ShareSource> {
        match self {
            Self::Screens => Some(ShareSource::Screen),
            Self::Windows => Some(ShareSource::Window),
            Self::Cameras => None,
        }
    }
}

/// User action on the launcher. Only [`Self::Share`] makes anything leave
/// this computer (F486).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum LauncherIntent {
    /// Opens it on this tab, or on the first possible one.
    Open(LauncherTab),
    /// "Change the source or the quality": opens it at the settings of what is
    /// shared, the screen or the window before the webcam (F458).
    Change,
    /// Opens or closes the menu of the button, something being shared already
    /// (F458).
    ToggleMenu,
    /// Closes that menu: a click elsewhere in the window.
    CloseMenu,
    /// Shows another tab: what was chosen in the previous one is released.
    ShowTab(LauncherTab),
    /// Click on a thumbnail (Windows): this source is seen in the preview.
    PickSource(SourceKey),
    /// "Choose" (macOS): opens the picker of the system for this tab.
    PickInSystem,
    /// To the settings of what is chosen.
    Next,
    /// Back to the choice.
    Back,
    /// Definition of the share.
    SetDefinition(Definition),
    /// Its images per second.
    SetSmoothness(Smoothness),
    /// "Share the sound".
    ToggleSound,
    /// Definition of the webcam.
    SetWebcamDefinition(WebcamDefinition),
    /// Opens the settings of the system where the access to the camera is
    /// given (F449).
    OpenCameraSettings,
    /// "Share": what is in the preview goes out.
    Share,
    /// Closes it: every capture it started stops (F455).
    Close,
}

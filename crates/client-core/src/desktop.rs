//! The desktop system the client runs on, for the rules that differ from
//! one to the other: what the window's title bar covers (F268), how a
//! downloaded file is shown in the system's file browser (F269). The
//! rules take it as a value, so that each system's is tested on any.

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

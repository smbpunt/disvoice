//! Actions on the imported themes (F503, F504), in the "Appearance" tab.
//! Choosing one goes through [`Intent::SetTheme`](super::Intent::SetTheme),
//! like any other theme.

use std::path::PathBuf;

use crate::app::themes::library::ImportedId;

/// Action on the imported themes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ThemeIntent {
    /// Theme file chosen in the system picker, to import (F503).
    Import(PathBuf),
    /// "Replace" of the question asked for a theme of the same name.
    ConfirmReplace,
    /// Asks to remove this imported theme; a confirmation follows (F504).
    Remove(ImportedId),
    /// "Remove" of that confirmation.
    ConfirmRemove,
    /// Gives up the question asked, or closes what the last import says.
    Dismiss,
}

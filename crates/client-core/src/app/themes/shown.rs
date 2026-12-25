//! Which theme applies (F161, F162, F493, F504), as a pure function: the only rule
//! there is.

use disvoice_theme::BuiltIn;

use super::library::ImportedId;
use crate::app::interface_prefs::{Appearance, ThemeChoice};

/// A theme that may be at hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Candidate {
    /// One of the five of Disvoice.
    BuiltIn(BuiltIn),
    /// An imported one.
    Imported(ImportedId),
}

/// Themes that suit, by order of preference: the one chosen, then that of the
/// system, which also stands in for a chosen one that cannot be read.
pub(super) fn candidates(choice: ThemeChoice, system: Appearance) -> [Candidate; 2] {
    let system = match system {
        Appearance::Light => BuiltIn::Light,
        Appearance::Dark => BuiltIn::Dark,
    };
    let chosen = match choice {
        ThemeChoice::Imported(id) => return [Candidate::Imported(id), Candidate::BuiltIn(system)],
        ThemeChoice::System => system,
        ThemeChoice::Light => BuiltIn::Light,
        ThemeChoice::Dark => BuiltIn::Dark,
        ThemeChoice::Neon => BuiltIn::Neon,
        ThemeChoice::BlackAndRed => BuiltIn::BlackAndRed,
        ThemeChoice::LightLines => BuiltIn::LightLines,
    };
    [chosen, system].map(Candidate::BuiltIn)
}

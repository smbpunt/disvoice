//! Which theme applies (F161, F162, F493), as a pure function: the only rule
//! there is.

use disvoice_theme::BuiltIn;

use crate::app::interface_prefs::{Appearance, ThemeChoice};

/// Themes that suit, by order of preference: the one chosen, then that of the
/// system, which also stands in for a chosen one that cannot be read.
pub(super) fn candidates(choice: ThemeChoice, system: Appearance) -> [BuiltIn; 2] {
    let system = match system {
        Appearance::Light => BuiltIn::Light,
        Appearance::Dark => BuiltIn::Dark,
    };
    let chosen = match choice {
        ThemeChoice::System => system,
        ThemeChoice::Light => BuiltIn::Light,
        ThemeChoice::Dark => BuiltIn::Dark,
        ThemeChoice::Neon => BuiltIn::Neon,
        ThemeChoice::BlackAndRed => BuiltIn::BlackAndRed,
        ThemeChoice::LightLines => BuiltIn::LightLines,
    };
    [chosen, system]
}

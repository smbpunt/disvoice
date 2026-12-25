//! The five themes of Disvoice, described and read like any other (F493).

use crate::problem::Rejected;
use crate::read::Reading;
use crate::theme::Theme;

/// A theme of Disvoice. Its name is shown from the `i18n` catalogs, not from
/// its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuiltIn {
    /// « Clair », "Light".
    Light,
    /// « Sombre », "Dark".
    Dark,
    /// « Néon », "Neon".
    Neon,
    /// « Noir et rouge », "Black and Red".
    BlackAndRed,
    /// « Lignes de lumière », "Light Lines".
    LightLines,
}

impl BuiltIn {
    /// The five themes, in the order of the menu.
    pub const ALL: [Self; 5] = [
        Self::Light,
        Self::Dark,
        Self::Neon,
        Self::BlackAndRed,
        Self::LightLines,
    ];

    /// Its file.
    pub fn source(self) -> &'static str {
        match self {
            Self::Light => include_str!("../themes/light.toml"),
            Self::Dark => include_str!("../themes/dark.toml"),
            Self::Neon => include_str!("../themes/neon.toml"),
            Self::BlackAndRed => include_str!("../themes/black_and_red.toml"),
            Self::LightLines => include_str!("../themes/light_lines.toml"),
        }
    }

    /// The theme. The tests read the five files: a refusal cannot be shipped.
    pub fn theme(self) -> Result<Theme, Rejected> {
        Reading::built_in(self.source().as_bytes()).finish()
    }
}

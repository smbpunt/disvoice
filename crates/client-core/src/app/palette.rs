//! The nine colours a role can have (F592), by their names: the theme says
//! what each of them looks like.

/// A colour, by its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NamedColor {
    /// White.
    White,
    /// Blue.
    Blue,
    /// Green.
    Green,
    /// Violet.
    Violet,
    /// Pink.
    Pink,
    /// Orange.
    Orange,
    /// Turquoise.
    Turquoise,
    /// Yellow.
    Yellow,
    /// Gray.
    Gray,
}

impl NamedColor {
    /// All of them, in the order they are offered.
    pub const ALL: [Self; 9] = [
        Self::White,
        Self::Blue,
        Self::Green,
        Self::Violet,
        Self::Pink,
        Self::Orange,
        Self::Turquoise,
        Self::Yellow,
        Self::Gray,
    ];
}

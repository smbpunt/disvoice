//! The nine colours a role can have (F592), by their names: the theme says
//! what each of them looks like.

use disvoice_protocol::{RoleColor, RoleInfo};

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

    /// That of a nickname whose highest role is `role` (F617).
    pub(crate) fn of(role: Option<&RoleInfo>) -> Option<Self> {
        role.map(|role| role.color.into())
    }
}

impl From<RoleColor> for NamedColor {
    fn from(color: RoleColor) -> Self {
        match color {
            RoleColor::White => Self::White,
            RoleColor::Blue => Self::Blue,
            RoleColor::Green => Self::Green,
            RoleColor::Purple => Self::Violet,
            RoleColor::Pink => Self::Pink,
            RoleColor::Orange => Self::Orange,
            RoleColor::Turquoise => Self::Turquoise,
            RoleColor::Yellow => Self::Yellow,
            RoleColor::Gray | RoleColor::Unknown => Self::Gray,
        }
    }
}

impl From<NamedColor> for RoleColor {
    fn from(color: NamedColor) -> Self {
        match color {
            NamedColor::White => Self::White,
            NamedColor::Blue => Self::Blue,
            NamedColor::Green => Self::Green,
            NamedColor::Violet => Self::Purple,
            NamedColor::Pink => Self::Pink,
            NamedColor::Orange => Self::Orange,
            NamedColor::Turquoise => Self::Turquoise,
            NamedColor::Yellow => Self::Yellow,
            NamedColor::Gray => Self::Gray,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F592: the nine colours of the protocol are the nine offered, in the same
    /// order.
    #[test]
    fn the_colours_are_those_of_the_protocol() {
        assert_eq!(RoleColor::ALL.map(NamedColor::from), NamedColor::ALL);
        assert_eq!(NamedColor::ALL.map(RoleColor::from), RoleColor::ALL);
    }
}

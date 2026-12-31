//! Colours of a role, in English.

use crate::app::NamedColor;

pub(crate) fn name(color: NamedColor) -> &'static str {
    match color {
        NamedColor::White => "White",
        NamedColor::Blue => "Blue",
        NamedColor::Green => "Green",
        NamedColor::Violet => "Violet",
        NamedColor::Pink => "Pink",
        NamedColor::Orange => "Orange",
        NamedColor::Turquoise => "Turquoise",
        NamedColor::Yellow => "Yellow",
        NamedColor::Gray => "Gray",
    }
}

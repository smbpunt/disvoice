//! Couleurs d'un rôle, en français.

use crate::app::NamedColor;

pub(crate) fn name(color: NamedColor) -> &'static str {
    match color {
        NamedColor::White => "Blanc",
        NamedColor::Blue => "Bleu",
        NamedColor::Green => "Vert",
        NamedColor::Violet => "Violet",
        NamedColor::Pink => "Rose",
        NamedColor::Orange => "Orange",
        NamedColor::Turquoise => "Turquoise",
        NamedColor::Yellow => "Jaune",
        NamedColor::Gray => "Gris",
    }
}

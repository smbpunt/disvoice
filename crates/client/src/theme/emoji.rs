//! Dimensions des emojis : sélecteur (F203) et pastilles des réactions
//! (F206). Les mêmes en clair et en sombre.

use gpui::{Pixels, px};

/// Dimensions des emojis.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EmojiSizes {
    /// Côté d'une case de la grille du sélecteur.
    pub(crate) cell: Pixels,
    /// Emoji d'une case.
    pub(crate) glyph: Pixels,
    /// Cases par ligne de la grille.
    pub(crate) columns: usize,
    /// Largeur du sélecteur.
    pub(crate) picker_width: Pixels,
    /// Hauteur de la grille, qui défile.
    pub(crate) grid_height: Pixels,
    /// Largeur de l'infobulle « qui a réagi ».
    pub(crate) tip_width: Pixels,
}

impl EmojiSizes {
    pub(crate) fn new() -> Self {
        Self {
            cell: px(34.),
            glyph: px(20.),
            columns: 9,
            picker_width: px(330.),
            grid_height: px(238.),
            tip_width: px(260.),
        }
    }
}

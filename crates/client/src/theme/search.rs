//! Dimensions de la recherche (F220). Les mêmes en clair et en sombre.

use gpui::{Pixels, px};

/// Dimensions de la recherche.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SearchSizes {
    /// Largeur maximale de la barre de l'en-tête du chat, pastilles de
    /// portée comprises ; elle rétrécit avec la fenêtre.
    pub(crate) bar_width: Pixels,
}

impl SearchSizes {
    pub(crate) fn new() -> Self {
        Self {
            bar_width: px(360.),
        }
    }
}

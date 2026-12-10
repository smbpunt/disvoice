//! Dimensions de la recherche (F220). Les mêmes en clair et en sombre.

use gpui::{Pixels, px};

/// Dimensions de la recherche.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SearchSizes {
    /// Width of the search bar of the top row, magnifier included; it
    /// shrinks with the window down to `bar_min_width`.
    pub(crate) bar_width: Pixels,
    /// Width the bar never goes below: the placeholder stays readable.
    pub(crate) bar_min_width: Pixels,
}

impl SearchSizes {
    pub(crate) fn new() -> Self {
        Self {
            bar_width: px(340.),
            bar_min_width: px(200.),
        }
    }
}

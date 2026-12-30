//! Dimensions of the grid of the GIF library, in the administration (F588). The
//! same in light and dark.

use gpui::{Pixels, px};

/// Grid of the library.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GifGridSizes {
    /// Height of the picture of a cell.
    pub(crate) picture: Pixels,
    /// Height of what is under it, the field of its name included.
    pub(crate) name: Pixels,
    /// Least height of the grid; it takes what the window leaves.
    pub(crate) min_height: Pixels,
    /// Width of the window from which a row has a third cell.
    pub(crate) wide: Pixels,
}

impl GifGridSizes {
    pub(crate) fn new() -> Self {
        Self {
            picture: px(120.),
            name: px(38.),
            min_height: px(280.),
            wide: px(1000.),
        }
    }

    /// Cells per row, in a window `window` wide.
    pub(crate) fn columns(&self, window: Pixels) -> usize {
        if window < self.wide { 2 } else { 3 }
    }
}

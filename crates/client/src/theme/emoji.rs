//! Emoji dimensions: picker (F203) and reaction badges
//! (F206). The same in light and dark.

use gpui::{Pixels, px};

/// Emoji dimensions.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EmojiSizes {
    /// Side of a cell of the picker grid.
    pub(crate) cell: Pixels,
    /// Emoji of a cell.
    pub(crate) glyph: Pixels,
    /// Cells per row of the grid.
    pub(crate) columns: usize,
    /// Width of the picker.
    pub(crate) picker_width: Pixels,
    /// Height of the grid, which scrolls.
    pub(crate) grid_height: Pixels,
    /// Width of the "who reacted" tooltip.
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

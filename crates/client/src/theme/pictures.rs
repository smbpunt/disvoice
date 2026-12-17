//! Dimensions of the files of a message and of the image viewer (F240 to
//! F243). The same in light and dark.

use gpui::{Pixels, px};

/// Files of a message and the image viewer.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PictureSizes {
    /// Width of a file card.
    pub(crate) card_width: Pixels,
    /// Side of the round arrow buttons of the viewer.
    pub(crate) arrow: Pixels,
    /// Height of the bar of the viewer (name, "Save as", close).
    pub(crate) viewer_bar: Pixels,
}

impl PictureSizes {
    pub(crate) fn new() -> Self {
        Self {
            card_width: px(320.),
            arrow: px(40.),
            viewer_bar: px(48.),
        }
    }
}

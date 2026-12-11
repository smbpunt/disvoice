//! Dimensions of the controls of the watched share in the call view
//! (F263). The same in light and dark.

use gpui::{Pixels, px};

/// Controls of the watched share.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ViewerSizes {
    /// Least width left to the title of the share beside the labelled
    /// commands: below, the commands keep only their icon.
    pub(crate) title_min: Pixels,
    /// Width of the title before the row shares out its room: none, it
    /// takes what the rest leaves, and adds nothing to the row's least
    /// width.
    pub(crate) title_basis: Pixels,
}

impl ViewerSizes {
    pub(crate) fn new() -> Self {
        Self {
            title_min: px(160.),
            title_basis: px(0.),
        }
    }
}

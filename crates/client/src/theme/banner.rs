//! Dimensions of the banner of what a voice channel plays (F528). The same in
//! light and dark.

use gpui::{Pixels, px};

/// Banner of what plays.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BannerSizes {
    /// Width a volume asks for: below, it goes to the next line.
    pub(crate) volume: Pixels,
    /// Width of the text of a volume: the bar beside it does not move under
    /// the pointer when the value changes.
    pub(crate) value: Pixels,
}

impl BannerSizes {
    pub(crate) fn new() -> Self {
        Self {
            volume: px(120.),
            value: px(38.),
        }
    }
}

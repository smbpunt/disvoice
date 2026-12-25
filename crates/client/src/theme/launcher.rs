//! Dimensions of the launcher of the shares (F448). The same in light and dark.

use gpui::{Pixels, px};

/// Launcher.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LauncherSizes {
    /// Width of its card.
    pub(crate) width: Pixels,
    /// Height of its card, less in a window that is not as high: the preview
    /// is what shrinks.
    pub(crate) height: Pixels,
    /// Height of what is under the preview, the same at both steps: the
    /// preview does not move.
    pub(crate) body: Pixels,
    /// Width and height of the thumbnail of a source.
    pub(crate) thumbnail: (Pixels, Pixels),
}

impl LauncherSizes {
    pub(crate) fn new() -> Self {
        Self {
            width: px(760.),
            height: px(720.),
            body: px(172.),
            thumbnail: (px(163.), px(92.)),
        }
    }
}

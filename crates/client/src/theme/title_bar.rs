//! Sizes of the top row, title bar of the main window (F228). The same in
//! light and dark; each platform only has its own; elsewhere the native
//! title bar stays.

use gpui::{Pixels, px};
#[cfg(target_os = "macos")]
use gpui::{Point, point};

/// Sizes of the top row.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TitleBarSizes {
    /// Place of the system buttons (macOS), from the top left. They must
    /// stay inside the system's title bar strip (28 pt), or AppKit does
    /// not hit-test their lower part: GPUI puts their bottom at
    /// `strip − y − height`, so `y` is at most 28 − 14 = 14; 12 leaves room
    /// for slightly taller buttons. They sit a little above the centre of
    /// the row (60 pt).
    #[cfg(target_os = "macos")]
    pub(crate) traffic_lights: Point<Pixels>,
    /// Width left to the system buttons on the left of the row (macOS):
    /// nothing clickable under them.
    #[cfg(target_os = "macos")]
    pub(crate) traffic_lights_width: Pixels,
    /// Width of a window button drawn by the client (Windows).
    #[cfg(target_os = "windows")]
    pub(crate) caption_button_width: Pixels,
}

impl TitleBarSizes {
    pub(crate) fn new() -> Self {
        Self {
            #[cfg(target_os = "macos")]
            traffic_lights: point(px(18.), px(12.)),
            #[cfg(target_os = "macos")]
            traffic_lights_width: px(76.),
            #[cfg(target_os = "windows")]
            caption_button_width: px(46.),
        }
    }
}

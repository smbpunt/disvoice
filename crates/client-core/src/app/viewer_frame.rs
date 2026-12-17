//! Where the image viewer puts its bar and its image in the window
//! (F268). Over the viewer, the client keeps a strip in place of its top
//! row: it moves the window and carries the system's buttons (the
//! traffic lights at the top left on macOS, the window buttons at the
//! top right on Windows). A press there starts a window move, so a
//! button under it never gets its click: "Save as" did nothing. The
//! viewer's bar ("Save as", "Close") goes under that strip, and the image
//! is centred in the window, with as much room below as above. Pure rule:
//! the heights come from the interface.

use crate::desktop::DesktopSystem;

/// Vertical room of the viewer, in pixels from the window's edges.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewerInsets {
    /// From the top of the window to the top of the bar.
    pub bar_top: f32,
    /// Room kept above the image and as much below it, so that it is
    /// centred in the window.
    pub stage_inset: f32,
}

/// The viewer's room on `system`, under a drawn top row `title_row`
/// high, with a bar `bar` high. On macOS and Windows the client draws the
/// top row, and the whole row is the window's: the bar starts below it.
/// Elsewhere the native title bar is outside the window's content.
pub fn viewer_insets(system: DesktopSystem, title_row: f32, bar: f32) -> ViewerInsets {
    let bar_top = match system {
        DesktopSystem::MacOs | DesktopSystem::Windows => title_row,
        DesktopSystem::Other => 0.,
    };
    ViewerInsets {
        bar_top,
        stage_inset: bar_top + bar,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The client's top row (a 44 px button and 8 px above and below) and
    /// the viewer's bar.
    const ROW: f32 = 60.;
    const BAR: f32 = 48.;

    /// F268: on macOS (traffic lights at the top left) and Windows (window
    /// buttons at the top right, 46 × 32 inside the row), "Save as" and
    /// "Close" lie entirely below the strip that moves the window. The old
    /// viewer put its bar at the top of the window, under the strip.
    #[test]
    fn the_bar_stays_below_the_title_strip_on_macos_and_windows() {
        for system in [DesktopSystem::MacOs, DesktopSystem::Windows] {
            let insets = viewer_insets(system, ROW, BAR);
            assert!(insets.bar_top >= ROW, "{system:?}: {insets:?}");
            assert!(insets.bar_top < ROW + 0.5, "no room lost: {insets:?}");
            assert!(insets.bar_top >= 32., "below Windows' window buttons");
        }
    }

    /// Elsewhere the native title bar is outside the window: the bar starts
    /// at the top.
    #[test]
    fn a_native_title_bar_leaves_the_top_free() {
        let insets = viewer_insets(DesktopSystem::Other, ROW, BAR);
        assert_eq!(insets.bar_top, 0.);
        assert_eq!(insets.stage_inset, BAR);
    }

    /// F268: the image has as much room below as above, beyond the bar,
    /// so it is centred in the window on every system.
    #[test]
    fn the_image_is_centred_below_the_bar() {
        for system in [
            DesktopSystem::MacOs,
            DesktopSystem::Windows,
            DesktopSystem::Other,
        ] {
            let insets = viewer_insets(system, ROW, BAR);
            assert_eq!(insets.stage_inset, insets.bar_top + BAR, "{system:?}");
        }
    }
}

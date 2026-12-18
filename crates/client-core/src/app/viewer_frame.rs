//! Where the image viewer puts its bar and its image in the window
//! (F268). Over the viewer, the client keeps a strip in place of its top
//! row: it moves the window and carries the system's buttons (the
//! traffic lights at the top left on macOS, the window buttons at the
//! top right on Windows). A press there starts a window move, so a
//! button under it never gets its click: "Save as" did nothing. The
//! viewer's bar ("Save as", "Close") goes under that strip, and the image
//! is centred in the window, with as much room below as above, given its
//! size in points ([`ViewerInsets::picture_frame`]): left to the layout
//! engine, a photo got its height from its width and ran off the window
//! (B3). Pure rule: the heights come from the interface.

use crate::desktop::DesktopSystem;
use crate::files::display::fitted;

/// Vertical room of the viewer, in pixels from the window's edges.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewerInsets {
    /// From the top of the window to the top of the bar.
    pub bar_top: f32,
    /// Room kept above the image and as much below it, so that it is
    /// centred in the window.
    pub stage_inset: f32,
}

/// Rectangle of the viewer's picture, in points from the window's top
/// left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PictureFrame {
    /// From the window's left edge.
    pub left: f32,
    /// From the window's top edge.
    pub top: f32,
    /// Width drawn.
    pub width: f32,
    /// Height drawn.
    pub height: f32,
}

impl ViewerInsets {
    /// Where the picture of `picture` (width, height) pixels goes in a
    /// window of `window` (width, height) points, `side` points being
    /// kept at its left and at its right for the arrows: between the bar
    /// and as much room below, at its size or reduced to fit, proportions
    /// kept, centred. Never under the bar, never off the window.
    pub fn picture_frame(self, window: (f32, f32), side: f32, picture: (u64, u64)) -> PictureFrame {
        let side = side.max(0.);
        let stage = (window.0 - 2. * side, window.1 - 2. * self.stage_inset);
        let ((left, top), (width, height)) = fitted(picture.0, picture.1, stage);
        PictureFrame {
            left: side + left,
            top: self.stage_inset + top,
            width,
            height,
        }
    }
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

    /// Room kept at each side for an arrow and its margins.
    const SIDE: f32 = 64.;
    const WINDOW: (f32, f32) = (1_440., 900.);

    fn frame(window: (f32, f32), picture: (u64, u64)) -> PictureFrame {
        viewer_insets(DesktopSystem::MacOs, ROW, BAR).picture_frame(window, SIDE, picture)
    }

    /// The picture lies between the arrows' columns, below the bar and
    /// above as much room, centred in the window.
    fn assert_fitted_and_centred(frame: PictureFrame, window: (f32, f32)) {
        let below_bar = ROW + BAR;
        assert!(frame.left >= SIDE - 0.01, "{frame:?}");
        assert!(
            frame.left + frame.width <= window.0 - SIDE + 0.01,
            "{frame:?}"
        );
        assert!(frame.top >= below_bar - 0.01, "under the bar: {frame:?}");
        assert!(
            frame.top + frame.height <= window.1 - below_bar + 0.01,
            "{frame:?}"
        );
        assert!(
            (frame.left + frame.width / 2. - window.0 / 2.).abs() < 0.01,
            "{frame:?}"
        );
        assert!(
            (frame.top + frame.height / 2. - window.1 / 2.).abs() < 0.01,
            "{frame:?}"
        );
    }

    /// B3: a phone photo, upright (3024 × 4032), reduced to the room's
    /// height, proportions kept, centred; it used to run off the window,
    /// under "Save as" and "Close".
    #[test]
    fn a_huge_portrait_photo_fits_the_window_centred() {
        let frame = frame(WINDOW, (3_024, 4_032));
        assert_fitted_and_centred(frame, WINDOW);
        assert!(
            (frame.height - (900. - 2. * 108.)).abs() < 0.01,
            "{frame:?}"
        );
        assert!(
            (frame.width / frame.height - 0.75).abs() < 0.001,
            "{frame:?}"
        );
    }

    /// B3: a landscape photo and a panorama, reduced and centred.
    #[test]
    fn a_huge_landscape_photo_fits_the_window_centred() {
        for picture in [(4_032, 3_024), (2_560, 1_440), (10_000, 1_000)] {
            let frame = frame(WINDOW, picture);
            assert_fitted_and_centred(frame, WINDOW);
            let ratio = picture.0 as f32 / picture.1 as f32;
            assert!(
                (frame.width / frame.height - ratio).abs() < 0.01,
                "{frame:?}"
            );
        }
        let panorama = frame(WINDOW, (10_000, 1_000));
        assert!((panorama.width - (1_440. - 2. * SIDE)).abs() < 0.01);
    }

    /// A small picture keeps its size, centred.
    #[test]
    fn a_small_picture_is_not_enlarged_and_is_centred() {
        let frame = frame(WINDOW, (200, 100));
        assert_eq!(
            frame,
            PictureFrame {
                left: 620.,
                top: 400.,
                width: 200.,
                height: 100.,
            }
        );
    }

    /// Resizing the window fits the picture again to the new room.
    #[test]
    fn the_picture_follows_the_window_size() {
        for window in [(800., 600.), (1_024., 1_400.), (3_000., 2_000.)] {
            assert_fitted_and_centred(frame(window, (1_920, 2_560)), window);
        }
    }

    /// A window smaller than the viewer's margins draws nothing, rather
    /// than a picture over the bar; a picture with no sides stays a point.
    #[test]
    fn a_tiny_window_or_an_empty_picture_stays_in_bounds() {
        let tiny = frame((100., 150.), (1_920, 2_560));
        assert_eq!((tiny.width, tiny.height), (0., 0.));
        assert!(tiny.top >= ROW + BAR, "{tiny:?}");
        let empty = frame(WINDOW, (0, 0));
        assert_fitted_and_centred(empty, WINDOW);
        assert_eq!((empty.width, empty.height), (1., 1.));
    }
}

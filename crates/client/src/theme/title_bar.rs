//! Sizes of the top row, title bar of the main window (F228). The same in
//! light and dark; each platform only has its own; elsewhere the native
//! title bar stays.

#[cfg(any(target_os = "windows", test))]
use gpui::{Hsla, rgb};
use gpui::{Pixels, px};
#[cfg(target_os = "macos")]
use gpui::{Point, point};

#[cfg(any(target_os = "windows", test))]
use super::Colors;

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
    /// Window buttons drawn by the client (Windows).
    #[cfg(target_os = "windows")]
    pub(crate) caption_buttons: CaptionButtons,
}

impl TitleBarSizes {
    pub(crate) fn new() -> Self {
        Self {
            #[cfg(target_os = "macos")]
            traffic_lights: point(px(18.), px(12.)),
            #[cfg(target_os = "macos")]
            traffic_lights_width: px(76.),
            #[cfg(target_os = "windows")]
            caption_buttons: CaptionButtons::WINDOWS,
        }
    }
}

/// Window buttons drawn by the client on Windows (F264): the size of the
/// system's at 100 % scale (GPUI pixels follow the display scale), flush
/// with the top right corner of the window, whatever the height of the row.
#[cfg(any(target_os = "windows", test))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CaptionButtons {
    /// Width of one button.
    pub(crate) width: Pixels,
    /// Height of the buttons, from the top edge of the window.
    pub(crate) height: Pixels,
}

#[cfg(any(target_os = "windows", test))]
impl CaptionButtons {
    /// Those of Windows 10 and 11: 46 × 32.
    pub(crate) const WINDOWS: Self = Self {
        width: px(46.),
        height: px(32.),
    };
}

/// A window button drawn by the client (Windows); "maximise" becomes
/// "restore" when the window is maximised.
#[cfg(any(target_os = "windows", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CaptionButton {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// Visible size of the drawing in a window button of Windows, at 100 %.
#[cfg(any(target_os = "windows", test))]
const GLYPH: f32 = 10.;

/// Side of the viewBox of a Lucide icon.
#[cfg(any(target_os = "windows", test))]
const VIEW_BOX: f32 = 24.;

#[cfg(any(target_os = "windows", test))]
impl CaptionButton {
    /// Span of the drawing of its Lucide icon, in viewBox units: `minus`
    /// from 5 to 19, `square` from 3 to 21, `copy` from 2 to 22, `x` from
    /// 6 to 18.
    fn extent(self) -> f32 {
        match self {
            Self::Minimize => 14.,
            Self::Maximize => 18.,
            Self::Restore => 20.,
            Self::Close => 12.,
        }
    }

    /// Side to give its icon so that the drawing itself measures 10 px,
    /// like the system's (F264): the icon has a margin inside its viewBox,
    /// so its side is `10 × 24 / extent` (the cross: 10 × 24 / 12 = 20).
    pub(crate) fn icon_side(self) -> Pixels {
        px(GLYPH * VIEW_BOX / self.extent())
    }
}

/// Red of "close" under the pointer, that of Windows 11.
#[cfg(any(target_os = "windows", test))]
const CLOSE_RED: u32 = 0xC4_2B_1C;

/// Background and drawing of a window button under the pointer: "close"
/// turns red with a white cross, as in Windows; the others take the hover
/// background of the theme (F264).
#[cfg(any(target_os = "windows", test))]
pub(crate) fn caption_hover(button: CaptionButton, color: &Colors) -> (Hsla, Hsla) {
    match button {
        CaptionButton::Close => (rgb(CLOSE_RED).into(), gpui::white()),
        CaptionButton::Minimize | CaptionButton::Maximize | CaptionButton::Restore => {
            (color.hover, color.text)
        }
    }
}

#[cfg(test)]
mod tests {
    use disvoice_theme::BuiltIn;

    use super::*;
    use crate::theme::built_in;

    const ALL: [CaptionButton; 4] = [
        CaptionButton::Minimize,
        CaptionButton::Maximize,
        CaptionButton::Restore,
        CaptionButton::Close,
    ];

    /// F264: each drawing measures 10 px, as in Windows, and its icon fits
    /// in its 46 × 32 button.
    #[test]
    fn each_drawing_measures_10_px_inside_its_button() {
        let sides = ALL.map(|button| f32::from(button.icon_side()));
        let expected = [10. * 24. / 14., 10. * 24. / 18., 12., 20.];
        for (side, expected) in sides.iter().zip(expected) {
            assert!((side - expected).abs() < 0.01, "{side} vs {expected}");
        }
        let buttons = CaptionButtons::WINDOWS;
        for button in ALL {
            let side = button.icon_side();
            assert!(side < buttons.height && side < buttons.width, "{button:?}");
        }
    }

    /// F264: "close" is red under the pointer, with a white cross, in every
    /// theme; the others are not.
    #[test]
    fn close_turns_red_on_hover() {
        for theme in BuiltIn::ALL {
            let colors = built_in(theme).color;
            let red: Hsla = rgb(0xC42B1C).into();
            assert_eq!(
                caption_hover(CaptionButton::Close, &colors),
                (red, gpui::white())
            );
            for button in [
                CaptionButton::Minimize,
                CaptionButton::Maximize,
                CaptionButton::Restore,
            ] {
                assert_eq!(caption_hover(button, &colors), (colors.hover, colors.text));
            }
        }
    }
}

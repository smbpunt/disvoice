//! Watched share window (F154): where to open it. Size and position
//! kept, if the kept screen is still plugged in and the window is still seen
//! there; otherwise at the center of the main screen. Pure logic: the list
//! of screens comes from the interface.
//!
//! Frame of reference: the one GPUI gives, the same for the screen and for the window
//! opened on it. On Windows, global coordinates; on macOS, each
//! screen has its origin at (0, 0) and the window is placed relative to its
//! screen. The rule compares a window only with its own screen: it holds
//! in both frames. The tests take the global frame.

use serde::{Deserialize, Serialize};

/// Size of the window at its first opening, in points.
const FIRST_SIZE: (u32, u32) = (960, 540);

/// Part of the window that must stay on its screen, in points, in
/// each direction, so that it can still be grabbed.
const MIN_VISIBLE: i64 = 64;

/// Rectangle in points of the screen (origin at top left), of
/// non-zero size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "RawRect")]
pub struct ScreenRect {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

#[derive(Deserialize)]
struct RawRect {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

impl TryFrom<RawRect> for ScreenRect {
    type Error = &'static str;

    fn try_from(raw: RawRect) -> Result<Self, Self::Error> {
        Self::new(raw.x, raw.y, raw.width, raw.height).ok_or("rectangle vide")
    }
}

impl ScreenRect {
    /// Rectangle; `None` if its width or height is zero.
    pub fn new(x: i32, y: i32, width: u32, height: u32) -> Option<Self> {
        (width > 0 && height > 0).then_some(Self {
            x,
            y,
            width,
            height,
        })
    }

    /// Bord gauche.
    pub fn x(self) -> i32 {
        self.x
    }

    /// Bord haut.
    pub fn y(self) -> i32 {
        self.y
    }

    /// Largeur.
    pub fn width(self) -> u32 {
        self.width
    }

    /// Hauteur.
    pub fn height(self) -> u32 {
        self.height
    }

    /// Width and height common to the two rectangles.
    fn overlap(self, other: Self) -> (i64, i64) {
        let span = |start: i32, length: u32, other_start: i32, other_length: u32| {
            let end = i64::from(start) + i64::from(length);
            let other_end = i64::from(other_start) + i64::from(other_length);
            end.min(other_end) - i64::from(start).max(i64::from(other_start))
        };
        (
            span(self.x, self.width, other.x, other.width),
            span(self.y, self.height, other.y, other.height),
        )
    }

    /// Same place, size reduced to that of `area` if needed.
    fn fitted_to(self, area: Self) -> Self {
        Self {
            width: self.width.min(area.width),
            height: self.height.min(area.height),
            ..self
        }
    }

    /// Rectangle of this size (reduced to that of `area` if needed),
    /// centered in `area`.
    fn centered_in(self, area: Self) -> Self {
        let width = self.width.min(area.width);
        let height = self.height.min(area.height);
        let offset = |outer: u32, inner: u32| {
            // `inner <= outer`: half of the gap fits in an i32.
            i32::try_from((outer - inner) / 2).unwrap_or(0)
        };
        Self {
            x: area.x.saturating_add(offset(area.width, width)),
            y: area.y.saturating_add(offset(area.height, height)),
            width,
            height,
        }
    }
}

/// Plugged-in screen, as the system describes it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Screen {
    /// Stable identifier from one launch to the next.
    pub id: String,
    /// Place and size of the screen.
    pub bounds: ScreenRect,
}

/// Place of the share window: its screen and its rectangle, in the
/// coordinates the system gives for this screen.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WindowPlacement {
    /// Identifier of the screen.
    pub screen: String,
    /// Place and size of the window.
    pub bounds: ScreenRect,
}

/// Where to open the share window (F154): at the kept place if its
/// screen is still there and it is seen there enough to be grabbed;
/// otherwise at the center of the main screen, with the kept size (or that
/// of a first opening). The size never exceeds that of the
/// screen.
pub fn viewer_window_placement(
    saved: Option<&WindowPlacement>,
    primary: &Screen,
    screens: &[Screen],
) -> WindowPlacement {
    if let Some(saved) = saved
        && let Some(screen) = screens
            .iter()
            .find(|screen| screen.id == saved.screen && visible_on(saved.bounds, screen.bounds))
    {
        return WindowPlacement {
            screen: saved.screen.clone(),
            bounds: saved.bounds.fitted_to(screen.bounds),
        };
    }
    let size = saved.map_or_else(
        || ScreenRect {
            x: 0,
            y: 0,
            width: FIRST_SIZE.0,
            height: FIRST_SIZE.1,
        },
        |saved| saved.bounds,
    );
    WindowPlacement {
        screen: primary.id.clone(),
        bounds: size.centered_in(primary.bounds),
    }
}

/// Does the window show enough on this screen?
fn visible_on(window: ScreenRect, screen: ScreenRect) -> bool {
    let (width, height) = window.overlap(screen);
    let needed = |length: u32| MIN_VISIBLE.min(i64::from(length));
    width >= needed(window.width) && height >= needed(window.height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, width: u32, height: u32) -> ScreenRect {
        ScreenRect::new(x, y, width, height).unwrap()
    }

    fn screen(id: &str, bounds: ScreenRect) -> Screen {
        Screen {
            id: id.to_owned(),
            bounds,
        }
    }

    fn placed(id: &str, bounds: ScreenRect) -> WindowPlacement {
        WindowPlacement {
            screen: id.to_owned(),
            bounds,
        }
    }

    /// Main 1920 × 1080 screen and a second screen to its right.
    fn two_screens() -> (Screen, Vec<Screen>) {
        let main = screen("principal", rect(0, 0, 1920, 1080));
        let second = screen("second", rect(1920, 0, 2560, 1440));
        (main.clone(), vec![main, second])
    }

    /// First opening: at the center of the main screen.
    #[test]
    fn first_opening_is_centered_on_the_primary_screen() {
        let (main, screens) = two_screens();
        let placement = viewer_window_placement(None, &main, &screens);
        assert_eq!(placement, placed("principal", rect(480, 270, 960, 540)));
    }

    /// F154: the kept place on the second screen is taken as is.
    #[test]
    fn a_saved_place_on_a_present_screen_is_kept() {
        let (main, screens) = two_screens();
        let saved = placed("second", rect(2100, 200, 1280, 720));
        assert_eq!(
            viewer_window_placement(Some(&saved), &main, &screens),
            saved
        );
    }

    /// F154: the kept screen is unplugged, the window returns to the center of
    /// the main screen, with its size.
    #[test]
    fn a_missing_screen_brings_the_window_to_the_primary_center() {
        let main = screen("principal", rect(0, 0, 1920, 1080));
        let saved = placed("second", rect(2100, 200, 1280, 720));
        let placement = viewer_window_placement(Some(&saved), &main, std::slice::from_ref(&main));
        assert_eq!(placement, placed("principal", rect(320, 180, 1280, 720)));
    }

    /// Screen present but window outside its surface (resolution changed):
    /// center of the main screen; size reduced to that of the screen.
    #[test]
    fn a_window_out_of_its_screen_is_centered() {
        let (main, screens) = two_screens();
        let saved = placed("second", rect(4460, 1400, 3000, 2000));
        let placement = viewer_window_placement(Some(&saved), &main, &screens);
        assert_eq!(placement, placed("principal", rect(0, 0, 1920, 1080)));
        // Sufficiently visible: kept.
        let edge = placed("principal", rect(1920 - 64, 1080 - 64, 800, 600));
        assert_eq!(viewer_window_placement(Some(&edge), &main, &screens), edge);
    }

    /// Place visible but larger than its screen (resolution lowered):
    /// same place, size brought down to that of the screen.
    #[test]
    fn a_saved_size_never_exceeds_its_screen() {
        let (main, screens) = two_screens();
        let saved = placed("principal", rect(100, 50, 2500, 1600));
        let placement = viewer_window_placement(Some(&saved), &main, &screens);
        assert_eq!(placement, placed("principal", rect(100, 50, 1920, 1080)));
    }

    #[test]
    fn an_empty_rectangle_is_refused() {
        assert_eq!(ScreenRect::new(0, 0, 0, 10), None);
        let text = r#"{"screen":"a","bounds":{"x":0,"y":0,"width":0,"height":5}}"#;
        assert!(serde_json::from_str::<WindowPlacement>(text).is_err());
    }
}

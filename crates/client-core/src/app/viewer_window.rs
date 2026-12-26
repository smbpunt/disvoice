//! Separate window of a watched video (F154, F464): where to open it. Size
//! and position kept, one of each kind of video, if the kept screen is still
//! plugged in and the window is still seen there; otherwise at the center of
//! the main screen; beside those already open, never right over one. Pure
//! logic: the list of screens comes from the interface.
//!
//! Frame of reference: the one GPUI gives, the same for the screen and for the window
//! opened on it. On Windows, global coordinates; on macOS, each
//! screen has its origin at (0, 0) and the window is placed relative to its
//! screen. The rule compares a window only with its own screen: it holds
//! in both frames. The tests take the global frame.

use disvoice_protocol::VideoKind;
use serde::{Deserialize, Serialize};

use super::audio_prefs::lenient;

/// Size of the window at its first opening, in points.
const FIRST_SIZE: (u32, u32) = (960, 540);

/// Part of the window that must stay on its screen, in points, in
/// each direction, so that it can still be grabbed.
const MIN_VISIBLE: i64 = 64;

/// Shift of a window from one already open at the same place, in points: its
/// title bar stays in sight.
const SHIFT: u32 = 32;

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
        Self::new(raw.x, raw.y, raw.width, raw.height).ok_or("empty rectangle")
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

    /// Left edge.
    pub fn x(self) -> i32 {
        self.x
    }

    /// Top edge.
    pub fn y(self) -> i32 {
        self.y
    }

    /// Width.
    pub fn width(self) -> u32 {
        self.width
    }

    /// Height.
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

    /// Same size, `by` points further right and down.
    fn shifted(self, by: u32) -> Self {
        let by = i32::try_from(by).unwrap_or(0);
        Self {
            x: self.x.saturating_add(by),
            y: self.y.saturating_add(by),
            ..self
        }
    }

    /// Would a window here hide the title bar of one at `other`?
    fn over(self, other: Self) -> bool {
        self.x.abs_diff(other.x) < SHIFT && self.y.abs_diff(other.y) < SHIFT
    }

    /// Entirely in `area`?
    fn within(self, area: Self) -> bool {
        self.overlap(area) == (i64::from(self.width), i64::from(self.height))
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

/// Last place of the separate window of each kind of video (F464): a webcam
/// is not watched at the size of a share, nor a YouTube video (F535).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct KeptWindows {
    #[serde(deserialize_with = "lenient")]
    share: Option<WindowPlacement>,
    #[serde(deserialize_with = "lenient")]
    webcam: Option<WindowPlacement>,
    /// That of the YouTube player.
    #[serde(deserialize_with = "lenient")]
    pub(crate) player: Option<WindowPlacement>,
}

impl KeptWindows {
    /// The place kept for this kind of video.
    pub(crate) fn of(&self, kind: VideoKind) -> Option<&WindowPlacement> {
        match kind {
            VideoKind::Share => self.share.as_ref(),
            VideoKind::Webcam => self.webcam.as_ref(),
        }
    }

    /// A window of this kind closed there.
    pub(crate) fn keep(&mut self, kind: VideoKind, placement: WindowPlacement) {
        match kind {
            VideoKind::Share => self.share = Some(placement),
            VideoKind::Webcam => self.webcam = Some(placement),
        }
    }
}

/// Where to open the separate window of a video (F154): at the kept place if its
/// screen is still there and it is seen there enough to be grabbed;
/// otherwise at the center of the main screen, with the kept size (or that
/// of a first opening). The size never exceeds that of the
/// screen. Shifted from `open`, the places of the windows already open.
pub fn viewer_window_placement(
    saved: Option<&WindowPlacement>,
    primary: &Screen,
    screens: &[Screen],
    open: &[WindowPlacement],
) -> WindowPlacement {
    let (placement, screen) = alone(saved, primary, screens);
    beside(placement, screen, open)
}

/// `placement`, shifted until it is over none of `open`; from the corner of
/// the screen again once it would leave it.
fn beside(
    placement: WindowPlacement,
    screen: ScreenRect,
    open: &[WindowPlacement],
) -> WindowPlacement {
    let mut place = placement.bounds;
    let mut corners = 0;
    // A window is in the way of two places at most, whatever the start.
    for _ in 0..=2 * open.len() {
        let mut others = open.iter().filter(|other| other.screen == placement.screen);
        if !others.any(|other| place.over(other.bounds)) {
            break;
        }
        place = place.shifted(SHIFT);
        if !place.within(screen) {
            corners += 1;
            let corner = ScreenRect {
                x: screen.x,
                y: screen.y,
                ..place
            };
            place = corner.shifted(SHIFT * corners);
        }
    }
    WindowPlacement {
        bounds: place,
        ..placement
    }
}

/// The place of a window without any other, and its screen.
fn alone(
    saved: Option<&WindowPlacement>,
    primary: &Screen,
    screens: &[Screen],
) -> (WindowPlacement, ScreenRect) {
    if let Some(saved) = saved
        && let Some(screen) = screens
            .iter()
            .find(|screen| screen.id == saved.screen && visible_on(saved.bounds, screen.bounds))
    {
        let placement = WindowPlacement {
            screen: saved.screen.clone(),
            bounds: saved.bounds.fitted_to(screen.bounds),
        };
        return (placement, screen.bounds);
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
    let placement = WindowPlacement {
        screen: primary.id.clone(),
        bounds: size.centered_in(primary.bounds),
    };
    (placement, primary.bounds)
}

/// Does the window show enough on this screen?
fn visible_on(window: ScreenRect, screen: ScreenRect) -> bool {
    let (width, height) = window.overlap(screen);
    let needed = |length: u32| MIN_VISIBLE.min(i64::from(length));
    width >= needed(window.width) && height >= needed(window.height)
}

#[cfg(test)]
mod tests;

//! Slow drift of the blobs (F496) and the rule that says whether the backdrop
//! moves (F497, F498), as pure logic on the time passed in: the interface
//! only keeps the timer this module asks for, and none while the backdrop is
//! still.

use std::f64::consts::TAU;
use std::time::{Duration, Instant};

use disvoice_theme::Blob;

use super::BlobImage;
use crate::app::interface_prefs::FixedBackdrop;
use crate::desktop::MotionPreference;

/// Time between two steps of the drift: twelve a second at most, whatever the
/// screen.
const STEP: Duration = Duration::from_nanos(83_333_334);
/// Time a blob takes to come back where it was.
const PERIOD: Duration = Duration::from_secs(24);
/// Most time a step counts for. Steps held up (busy machine, sleep) slow the
/// drift down, they never make it jump.
const LONGEST_STEP: Duration = Duration::from_millis(250);

/// What decides whether the backdrop moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackdropScene {
    /// The applied theme has a blob that drifts.
    pub drifts: bool,
    /// The window is the active one: neither hidden, nor minimized, nor
    /// behind another.
    pub window_active: bool,
    /// The settings page hides the backdrop.
    pub hidden: bool,
    /// "Fixed backdrop" (F498).
    pub fixed: FixedBackdrop,
    /// The system's request for fewer animations.
    pub motion: MotionPreference,
}

impl BackdropScene {
    /// Does the backdrop move?
    pub fn moves(self) -> bool {
        self.drifts
            && self.window_active
            && !self.hidden
            && self.fixed == FixedBackdrop::Off
            && self.motion == MotionPreference::Full
    }
}

/// Does one of these blobs move when the backdrop does?
pub(crate) fn drifts(blobs: &[Blob]) -> bool {
    blobs
        .iter()
        .any(|blob| blob.drift.get() > 0 && blob.opacity.get() > 0)
}

/// Movement of the backdrop: the time it has moved for, and the timer `T` of
/// the interface, which exists only while it moves.
#[derive(Debug)]
pub struct BackdropDrift<T> {
    /// Accumulated movement: it does not run while the backdrop is still.
    moved: Duration,
    running: Option<Running<T>>,
}

#[derive(Debug)]
struct Running<T> {
    /// Dropped, hence cancelled, as soon as the backdrop stops.
    _timer: T,
    last: Instant,
}

impl<T> Default for BackdropDrift<T> {
    fn default() -> Self {
        Self {
            moved: Duration::ZERO,
            running: None,
        }
    }
}

impl<T> BackdropDrift<T> {
    /// Follows what decides of the movement: `start` gives the timer, that
    /// calls [`Self::step`] each time the period it is given has passed. The
    /// one that runs is kept as long as the backdrop moves.
    pub fn follow(
        &mut self,
        scene: BackdropScene,
        now: Instant,
        start: impl FnOnce(Duration) -> T,
    ) {
        if !scene.moves() {
            self.running = None;
        } else if self.running.is_none() {
            self.running = Some(Running {
                _timer: start(STEP),
                last: now,
            });
        }
    }

    /// The period of the timer has passed.
    pub fn step(&mut self, now: Instant) {
        if let Some(running) = &mut self.running {
            let elapsed = now.saturating_duration_since(running.last);
            self.moved += elapsed.min(LONGEST_STEP);
            running.last = now;
        }
    }

    /// Time the backdrop has moved for.
    pub fn moved(&self) -> Duration {
        self.moved
    }
}

/// Shift of a blob from its place, in whole screen pixels: gpui draws an image
/// on whole pixels, so that a step that changes none has nothing to redraw.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BlobShift {
    /// To the right.
    pub x: i32,
    /// Downwards.
    pub y: i32,
}

impl BlobShift {
    /// Same distance, in points.
    pub fn points(self, scale: f32) -> (f32, f32) {
        (self.x as f32 / scale, self.y as f32 / scale)
    }

    /// Place given to GPUI to draw at `(x, y)` points, once shifted. GPUI
    /// takes the pixel below: aimed at the edge of one, a rounding would put
    /// the image a pixel back at some steps. Without a shift, the place is
    /// left as it is.
    pub fn place(self, (x, y): (f32, f32), scale: f32) -> (f32, f32) {
        let shifted = |from: f32, by: i32| match by {
            0 => from,
            _ => ((from * scale).floor() + by as f32 + 0.25) / scale,
        };
        (shifted(x, self.x), shifted(y, self.y))
    }
}

impl BlobImage {
    /// Shift of the blob after `moved` of movement, on a screen of this scale
    /// factor.
    pub fn shift(&self, moved: Duration, scale: f32) -> BlobShift {
        let (x, y) = place(f64::from(self.blob.drift.get()), moved);
        // At most 60 points: far within the integer.
        let pixels = |points: f64| (points * f64::from(scale)).round() as i32;
        BlobShift {
            x: pixels(x),
            y: pixels(y),
        }
    }
}

/// Distance to its place, in points, of a blob that drifts by `reach` at most:
/// an ellipse as wide as `reach`, crossed once per [`PERIOD`], from that very
/// place.
fn place(reach: f64, moved: Duration) -> (f64, f64) {
    let turn = (moved.as_secs_f64() / PERIOD.as_secs_f64()).fract() * TAU;
    (0.5 * reach * turn.sin(), 0.3 * reach * (1.0 - turn.cos()))
}

#[cfg(test)]
#[path = "drift/tests.rs"]
mod tests;

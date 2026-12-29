//! The bar under the video in fullscreen (F528), pure logic: it leaves after
//! three seconds without a move of the mouse, and is back at the first one, or
//! at a key. It stays as long as the mouse is on it, the progress is dragged or
//! something is wrong. Anywhere else than in fullscreen, there is no such rule.

use std::time::{Duration, Instant};

use crate::player::{PointerOver, PointerReport, PointerStep};

/// Time it stays once nothing calls for it. The one place to change should the
/// picture blink when it leaves or comes back (D18): with `None`, it never
/// leaves.
const STAYS: Option<Duration> = Some(Duration::from_secs(3));

/// Is the bar of the window drawn?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BarShown {
    /// Under the video.
    #[default]
    Shown,
    /// Gone: the video takes its place.
    Hidden,
}

/// What keeps the bar there besides the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum BarNeeded {
    /// The progress is dragged, or a problem is shown.
    Now,
    /// Nothing.
    No,
}

/// The bar of a fullscreen, since it opened.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FullscreenBar {
    /// Last thing that called for it.
    called: Instant,
    pointer: PointerOver,
    needed: BarNeeded,
    /// [`STAYS`].
    stays: Option<Duration>,
}

impl FullscreenBar {
    /// The fullscreen opens: the bar is seen first.
    pub(crate) fn new(now: Instant) -> Self {
        Self::staying(now, STAYS)
    }

    fn staying(now: Instant, stays: Option<Duration>) -> Self {
        Self {
            called: now,
            pointer: PointerOver::Elsewhere,
            needed: BarNeeded::No,
            stays,
        }
    }

    /// The mouse moved, or the bar came or went under it.
    pub(crate) fn pointer(&mut self, now: Instant, report: PointerReport) {
        let left = self.pointer == PointerOver::Bar && report.over == PointerOver::Elsewhere;
        self.pointer = report.over;
        if report.step == PointerStep::Moved || left {
            self.called = now;
        }
    }

    /// A key was pressed.
    pub(crate) fn key(&mut self, now: Instant) {
        self.called = now;
    }

    /// The three seconds start once it is no longer needed.
    pub(crate) fn needed(&mut self, now: Instant, needed: BarNeeded) {
        if needed == BarNeeded::Now || self.needed == BarNeeded::Now {
            self.called = now;
        }
        self.needed = needed;
    }

    pub(crate) fn shown(&self, now: Instant) -> BarShown {
        if self.held() || self.left(now) != Some(Duration::ZERO) {
            BarShown::Shown
        } else {
            BarShown::Hidden
        }
    }

    /// Time left before it leaves; `None`: it stays, or is gone.
    pub(crate) fn leaves_in(&self, now: Instant) -> Option<Duration> {
        self.left(now)
            .filter(|left| !self.held() && *left > Duration::ZERO)
    }

    fn held(&self) -> bool {
        self.pointer == PointerOver::Bar || self.needed == BarNeeded::Now
    }

    /// Time left without anything that calls for it; `None`: it never leaves.
    fn left(&self, now: Instant) -> Option<Duration> {
        let since = now.saturating_duration_since(self.called);
        self.stays.map(|stays| stays.saturating_sub(since))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use BarShown::{Hidden, Shown};

    const VIDEO: PointerReport = PointerReport {
        step: PointerStep::Moved,
        over: PointerOver::Elsewhere,
    };
    const BAR: PointerReport = PointerReport {
        step: PointerStep::Moved,
        over: PointerOver::Bar,
    };

    fn after(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    /// F528: gone after three seconds, back at the first move.
    #[test]
    fn it_leaves_after_three_seconds_and_a_move_brings_it_back() {
        let start = Instant::now();
        let mut bar = FullscreenBar::new(start);
        assert_eq!(bar.leaves_in(start), Some(Duration::from_secs(3)));
        assert_eq!(bar.shown(after(start, 2_999)), Shown);
        assert_eq!(bar.shown(after(start, 3_000)), Hidden);
        assert_eq!(bar.leaves_in(after(start, 3_000)), None, "no wake-up left");
        bar.pointer(after(start, 9_000), VIDEO);
        assert_eq!(bar.shown(after(start, 9_000)), Shown);
        bar.pointer(after(start, 11_000), VIDEO);
        assert_eq!(bar.shown(after(start, 13_999)), Shown, "since the last one");
        assert_eq!(bar.shown(after(start, 14_000)), Hidden);
    }

    /// F528: it stays under the mouse, then three seconds more.
    #[test]
    fn it_stays_under_the_mouse() {
        let start = Instant::now();
        let mut bar = FullscreenBar::new(start);
        bar.pointer(start, BAR);
        assert_eq!(bar.shown(after(start, 60_000)), Shown);
        assert_eq!(bar.leaves_in(after(start, 60_000)), None);
        bar.pointer(after(start, 60_000), VIDEO);
        assert_eq!(bar.shown(after(start, 62_999)), Shown);
        assert_eq!(bar.shown(after(start, 63_000)), Hidden);
    }

    /// F528: it stays while the progress is dragged or a problem is shown,
    /// then three seconds more.
    #[test]
    fn it_stays_as_long_as_it_is_needed() {
        let start = Instant::now();
        let mut bar = FullscreenBar::new(start);
        bar.needed(after(start, 5_000), BarNeeded::Now);
        assert_eq!(bar.shown(after(start, 5_000)), Shown, "back for a problem");
        assert_eq!(bar.shown(after(start, 60_000)), Shown);
        bar.needed(after(start, 60_000), BarNeeded::No);
        bar.needed(after(start, 61_000), BarNeeded::No);
        assert_eq!(bar.shown(after(start, 62_999)), Shown);
        assert_eq!(bar.shown(after(start, 63_000)), Hidden);
    }

    /// D18: the other choice, should the picture blink, is one value.
    #[test]
    fn it_can_be_told_never_to_leave() {
        let start = Instant::now();
        let bar = FullscreenBar::staying(start, None);
        assert_eq!(bar.shown(after(start, 3_600_000)), Shown);
        assert_eq!(bar.leaves_in(start), None, "nothing to wake for");
    }

    /// F528: a key brings it back too.
    #[test]
    fn a_key_brings_it_back() {
        let start = Instant::now();
        let mut bar = FullscreenBar::new(start);
        bar.key(after(start, 10_000));
        assert_eq!(bar.shown(after(start, 12_999)), Shown);
        assert_eq!(bar.shown(after(start, 13_000)), Hidden);
    }

    /// F528: the video that takes the place of the bar moves nothing.
    #[test]
    fn what_moves_under_a_still_mouse_does_not_bring_it_back() {
        let start = Instant::now();
        let mut bar = FullscreenBar::new(start);
        let still = PointerReport {
            step: PointerStep::Still,
            over: PointerOver::Elsewhere,
        };
        bar.pointer(after(start, 3_100), still);
        assert_eq!(bar.shown(after(start, 3_100)), Hidden);
    }
}

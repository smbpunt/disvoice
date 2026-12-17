//! Blinking of the caret of a text field (F275), as pure logic on the time
//! passed in: the caret is shown for one phase, hidden for the next, stays
//! solid while the user types or moves it, and neither blinks nor asks for
//! a redraw when the field has no focus, the window is in the background or
//! a selection is drawn in place of the caret.

use std::time::{Duration, Instant};

/// Time the caret stays shown, then hidden, as the systems do.
pub(crate) const CARET_BLINK_PHASE: Duration = Duration::from_millis(500);

/// Whether the field draws a caret that can blink.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaretScene {
    /// Focused field in the active window, without a selection.
    Blinking,
    /// Field without focus, window in the background, or a selection drawn
    /// in place of the caret: no caret and no timer.
    Still,
}

impl CaretScene {
    /// Scene of a field from its focus, the window's activation and its
    /// selection.
    pub fn new(field_focused: bool, window_active: bool, has_selection: bool) -> Self {
        if field_focused && window_active && !has_selection {
            CaretScene::Blinking
        } else {
            CaretScene::Still
        }
    }
}

/// What to draw now, and when to draw again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaretFrame {
    /// Is the caret drawn?
    pub visible: bool,
    /// Delay until the caret changes by itself; `None` when it never does:
    /// no redraw to ask for.
    pub redraw_in: Option<Duration>,
}

/// Blinking of one field: when its caret last restarted shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaretBlink {
    since: Instant,
    scene: CaretScene,
}

impl CaretBlink {
    /// Field whose caret is not drawn yet.
    pub fn new(now: Instant) -> Self {
        Self {
            since: now,
            scene: CaretScene::Still,
        }
    }

    /// Keystroke or caret move at `now`: the caret is solid, and blinks
    /// again one phase later.
    pub fn touch(&mut self, now: Instant) {
        self.since = now;
    }

    /// Caret at `now` in `scene`. When the caret comes back (focus gained,
    /// window brought to the front, selection collapsed), it restarts
    /// shown.
    pub fn frame(&mut self, now: Instant, scene: CaretScene) -> CaretFrame {
        if scene == CaretScene::Blinking && self.scene == CaretScene::Still {
            self.since = now;
        }
        self.scene = scene;
        match scene {
            CaretScene::Still => CaretFrame {
                visible: false,
                redraw_in: None,
            },
            CaretScene::Blinking => {
                let elapsed = now.saturating_duration_since(self.since).as_nanos();
                let phase = CARET_BLINK_PHASE.as_nanos();
                // The remainder is below one phase: it fits in 64 bits.
                let into = u64::try_from(elapsed % phase).unwrap_or_default();
                CaretFrame {
                    visible: (elapsed / phase).is_multiple_of(2),
                    redraw_in: Some(CARET_BLINK_PHASE - Duration::from_nanos(into)),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: Duration = Duration::from_millis(1);

    fn blinking(start: Instant) -> CaretBlink {
        let mut blink = CaretBlink::new(start);
        blink.frame(start, CaretScene::Blinking);
        blink
    }

    /// F275: shown for one phase, hidden for the next, shown again;
    /// checked just before and just after each switch.
    #[test]
    fn the_caret_switches_at_each_phase() {
        let start = Instant::now();
        let mut blink = blinking(start);
        let at = |blink: &mut CaretBlink, after: Duration| {
            blink.frame(start + after, CaretScene::Blinking)
        };
        let first = at(&mut blink, Duration::ZERO);
        assert_eq!(
            (first.visible, first.redraw_in),
            (true, Some(CARET_BLINK_PHASE))
        );
        let before = at(&mut blink, CARET_BLINK_PHASE - TICK);
        assert_eq!((before.visible, before.redraw_in), (true, Some(TICK)));
        let after = at(&mut blink, CARET_BLINK_PHASE);
        assert_eq!(
            (after.visible, after.redraw_in),
            (false, Some(CARET_BLINK_PHASE))
        );
        assert!(!at(&mut blink, CARET_BLINK_PHASE * 2 - TICK).visible);
        assert!(at(&mut blink, CARET_BLINK_PHASE * 2).visible);
        assert!(at(&mut blink, CARET_BLINK_PHASE * 3 - TICK).visible);
        assert!(!at(&mut blink, CARET_BLINK_PHASE * 3).visible);
    }

    /// F275: typing keeps the caret solid; blinking resumes one phase after
    /// the last keystroke.
    #[test]
    fn typing_pauses_the_blinking() {
        let start = Instant::now();
        let mut blink = blinking(start);
        let hidden = start + CARET_BLINK_PHASE + TICK;
        assert!(!blink.frame(hidden, CaretScene::Blinking).visible);
        blink.touch(hidden);
        let typed = blink.frame(hidden, CaretScene::Blinking);
        assert_eq!(
            (typed.visible, typed.redraw_in),
            (true, Some(CARET_BLINK_PHASE))
        );
        // Keystrokes closer than a phase: always shown.
        for step in 1..5 {
            let now = hidden + (CARET_BLINK_PHASE - TICK) * step;
            assert!(blink.frame(now, CaretScene::Blinking).visible);
            blink.touch(now);
        }
        let last = hidden + (CARET_BLINK_PHASE - TICK) * 4;
        assert!(
            blink
                .frame(last + CARET_BLINK_PHASE - TICK, CaretScene::Blinking)
                .visible
        );
        assert!(
            !blink
                .frame(last + CARET_BLINK_PHASE, CaretScene::Blinking)
                .visible
        );
    }

    /// F275: no focus, window in the background or a selection: no caret
    /// and no redraw; when the caret comes back, it starts shown.
    #[test]
    fn no_blinking_without_focus_or_active_window() {
        assert_eq!(CaretScene::new(true, true, false), CaretScene::Blinking);
        for (focused, active, selection) in [
            (false, true, false),
            (true, false, false),
            (true, true, true),
            (false, false, false),
        ] {
            assert_eq!(
                CaretScene::new(focused, active, selection),
                CaretScene::Still
            );
        }
        let start = Instant::now();
        let mut blink = blinking(start);
        let away = start + CARET_BLINK_PHASE + TICK;
        let still = blink.frame(away, CaretScene::Still);
        assert_eq!((still.visible, still.redraw_in), (false, None));
        let back = away + CARET_BLINK_PHASE * 3;
        let shown = blink.frame(back, CaretScene::Blinking);
        assert_eq!(
            (shown.visible, shown.redraw_in),
            (true, Some(CARET_BLINK_PHASE))
        );
    }
}

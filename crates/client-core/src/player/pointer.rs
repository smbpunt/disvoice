//! The mouse over the fullscreen of the YouTube player (F528), pure logic.
//! Neither GPUI nor our page is told of it there: the web component is in
//! front, and its frame is another site's. `disvoice-platform` reads where it
//! is ten times a second ([`PointerSeen`]); two places are compared, so that a
//! video that changes size under a still mouse is not a move.

use super::PlayerFrame;
use crate::desktop::PointerSeen;

/// Did the mouse move?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerStep {
    /// Yes, in the window.
    Moved,
    /// No: only what is under it changed.
    Still,
}

/// What the mouse is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PointerOver {
    /// The bar: anything of the window beside the video.
    Bar,
    /// The video, or out of the window.
    #[default]
    Elsewhere,
}

/// What the model is told of the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PointerReport {
    /// Did it move?
    pub step: PointerStep,
    /// What it is on.
    pub over: PointerOver,
}

/// What the interface last read of the mouse, in one window.
#[derive(Debug, Clone, Copy, Default)]
pub struct PointerReports {
    before: Option<(f64, f64)>,
    over: PointerOver,
}

impl PointerReports {
    /// The mouse as just read, `video` being laid there in the window: what to
    /// tell the model, nothing if nothing changed. The first reading says
    /// nothing of a move.
    pub fn read(&mut self, seen: PointerSeen, video: Option<PlayerFrame>) -> Option<PointerReport> {
        let over = over(seen, video);
        let before = self.before.replace(seen.on_screens);
        let moved = before.is_some_and(|before| before != seen.on_screens);
        let step = if moved && seen.in_window.is_some() {
            PointerStep::Moved
        } else {
            PointerStep::Still
        };
        let changed = std::mem::replace(&mut self.over, over) != over;
        (changed || step == PointerStep::Moved).then_some(PointerReport { step, over })
    }
}

/// Without a place for the video, nothing of the window is known to be the bar.
fn over(seen: PointerSeen, video: Option<PlayerFrame>) -> PointerOver {
    if video.is_none() || off_the_bar(seen, video) {
        PointerOver::Elsewhere
    } else {
        PointerOver::Bar
    }
}

/// Is the mouse surely not on the bar: out of the window, or on the video laid
/// there? GPUI is told of neither.
pub fn off_the_bar(seen: PointerSeen, video: Option<PlayerFrame>) -> bool {
    let Some((x, y)) = seen.in_window else {
        return true;
    };
    video.is_some_and(|video| {
        (video.x..video.x + video.width).contains(&x)
            && (video.y..video.y + video.height).contains(&y)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use PointerOver::{Bar, Elsewhere};
    use PointerStep::{Moved, Still};

    /// The video above a bar of 90 points.
    const WITH_BAR: PlayerFrame = PlayerFrame {
        x: 0.0,
        y: 0.0,
        width: 1512.0,
        height: 892.0,
    };
    /// The bar gone.
    const WHOLE: PlayerFrame = PlayerFrame {
        height: 982.0,
        ..WITH_BAR
    };

    fn at(x: f32, y: f32) -> PointerSeen {
        PointerSeen {
            on_screens: (f64::from(x) + 1000.0, f64::from(y)),
            in_window: Some((x, y)),
        }
    }

    fn report(step: PointerStep, over: PointerOver) -> Option<PointerReport> {
        Some(PointerReport { step, over })
    }

    #[test]
    fn only_a_move_or_a_change_under_it_is_told() {
        let mut mouse = PointerReports::default();
        assert_eq!(mouse.read(at(10.0, 10.0), Some(WITH_BAR)), None);
        assert_eq!(mouse.read(at(10.0, 10.0), Some(WITH_BAR)), None);
        let moved = mouse.read(at(11.0, 10.0), Some(WITH_BAR));
        assert_eq!(moved, report(Moved, Elsewhere));
        let on_bar = mouse.read(at(11.0, 900.0), Some(WITH_BAR));
        assert_eq!(on_bar, report(Moved, Bar));
        assert_eq!(mouse.read(at(11.0, 900.0), Some(WITH_BAR)), None);
    }

    /// F528: the video that grows over the place of the bar is not a move.
    #[test]
    fn a_video_that_changes_size_is_not_a_move() {
        let mut mouse = PointerReports::default();
        assert_eq!(mouse.read(at(11.0, 100.0), Some(WITH_BAR)), None);
        for video in [Some(WHOLE), Some(WITH_BAR), None, Some(WHOLE)] {
            assert_eq!(mouse.read(at(11.0, 100.0), video), None);
        }
        // Under a mouse at the bottom, the bar comes and goes, still.
        mouse.read(at(11.0, 950.0), Some(WHOLE));
        let came = mouse.read(at(11.0, 950.0), Some(WITH_BAR));
        assert_eq!(came, report(Still, Bar));
        let went = mouse.read(at(11.0, 950.0), Some(WHOLE));
        assert_eq!(went, report(Still, Elsewhere));
    }

    /// F528: what the bar says of a button goes with the mouse, in the separate
    /// window too, even without a video laid there.
    #[test]
    fn the_mouse_is_off_the_bar_on_the_video_or_out_of_the_window() {
        let away = PointerSeen {
            on_screens: (0.0, 0.0),
            in_window: None,
        };
        for video in [Some(WITH_BAR), None] {
            assert!(off_the_bar(away, video));
            assert!(!off_the_bar(at(10.0, 950.0), video));
        }
        assert!(off_the_bar(at(10.0, 10.0), Some(WITH_BAR)));
        assert!(!off_the_bar(at(10.0, 10.0), None));
    }

    /// The mouse used on another screen leaves the fullscreen alone.
    #[test]
    fn a_move_on_another_screen_is_not_told() {
        let mut mouse = PointerReports::default();
        mouse.read(at(11.0, 950.0), Some(WITH_BAR));
        let away = |x| PointerSeen {
            on_screens: (x, 0.0),
            in_window: None,
        };
        let left = mouse.read(away(-10.0), Some(WITH_BAR));
        assert_eq!(left, report(Still, Elsewhere));
        assert_eq!(mouse.read(away(-20.0), Some(WITH_BAR)), None);
    }
}

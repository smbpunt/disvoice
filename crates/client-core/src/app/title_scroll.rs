//! A title too long for its place, which slides while the pointer is on its
//! row (F567), as pure logic on the time passed in: it waits, slides to its
//! end, stops there, goes back to its start and does it again. Where nothing
//! slides, no redraw is asked for.

use std::time::{Duration, Instant};

use crate::desktop::MotionPreference;

/// Time the title waits at its start, each time.
const AT_START: Duration = Duration::from_secs(1);
/// Time it stops at its end.
const AT_END: Duration = Duration::from_millis(1500);
/// Points it slides by in a second.
const SPEED: f32 = 40.;
/// Time between two draws of a title that slides: thirty a second at most,
/// whatever the screen.
const STEP: Duration = Duration::from_nanos(33_333_334);

/// What decides whether a title slides.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TitleScene {
    /// Points of the title that its place does not show; none if it fits.
    pub overflow: f32,
    /// The pointer is on its row.
    pub pointed: bool,
    /// Something is being dragged, this row or another.
    pub dragging: bool,
    /// Animations that the system asks for.
    pub motion: MotionPreference,
}

impl TitleScene {
    /// Would it slide under the pointer? If not, the pointer changes nothing.
    pub fn can_slide(self) -> bool {
        self.overflow > 0. && self.motion == MotionPreference::Full
    }

    /// Time the title takes to slide to its end; `None`: it does not slide.
    fn travel(self) -> Option<Duration> {
        if !self.can_slide() || !self.pointed || self.dragging {
            return None;
        }
        // An endless width does not slide either.
        Duration::try_from_secs_f32(self.overflow / SPEED).ok()
    }
}

/// How the title is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TitlePlace {
    /// From its start, ended by "…" if it does not fit.
    AtRest,
    /// Whole, moved by this many points from its start.
    Slid(f32),
}

/// What to draw now, and when to draw again.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TitleFrame {
    /// How the title is drawn.
    pub place: TitlePlace,
    /// Delay until it changes by itself; `None` when it never does: no redraw
    /// to ask for.
    pub redraw_in: Option<Duration>,
}

impl TitleFrame {
    const STILL: Self = Self {
        place: TitlePlace::AtRest,
        redraw_in: None,
    };
}

/// Sliding of one title: since when, and by how many points it overflowed then.
/// It belongs to the item, not to its rank: the next item, once this one is
/// gone, starts from its own start.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TitleScroll {
    started: Option<(Instant, f32)>,
}

impl TitleScroll {
    /// The title at `now` in `scene`. It starts again from its start when the
    /// pointer comes back, once the row is let go, or in a place of another
    /// width.
    pub fn frame(&mut self, now: Instant, scene: TitleScene) -> TitleFrame {
        let Some(travel) = scene.travel() else {
            self.started = None;
            return TitleFrame::STILL;
        };
        let same = self.started.filter(|(_, was)| *was == scene.overflow);
        let (since, _) = *self.started.insert(same.unwrap_or((now, scene.overflow)));
        let round = AT_START + travel + AT_END;
        let into = remainder(now.saturating_duration_since(since), round);
        let Some(moved) = into.checked_sub(AT_START) else {
            return TitleFrame {
                place: TitlePlace::AtRest,
                redraw_in: Some(AT_START - into),
            };
        };
        if moved < travel {
            let step = STEP - remainder(moved, STEP);
            TitleFrame {
                place: TitlePlace::Slid((moved.as_secs_f32() * SPEED).min(scene.overflow)),
                redraw_in: Some(step.min(travel - moved)),
            }
        } else {
            TitleFrame {
                place: TitlePlace::Slid(scene.overflow),
                redraw_in: Some(round - into),
            }
        }
    }
}

/// What is left of `time` after as many whole `period` as it holds.
fn remainder(time: Duration, period: Duration) -> Duration {
    let left = time.as_nanos() % period.as_nanos();
    // Below one period, which is a few seconds: it fits in 64 bits.
    Duration::from_nanos(u64::try_from(left).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: Duration = Duration::from_millis(1);
    /// 80 points at 40 a second: two seconds.
    const POINTED: TitleScene = TitleScene {
        overflow: 80.,
        pointed: true,
        dragging: false,
        motion: MotionPreference::Full,
    };
    const TRAVEL: Duration = Duration::from_secs(2);

    fn rest(redraw_in: Duration) -> TitleFrame {
        TitleFrame {
            place: TitlePlace::AtRest,
            redraw_in: Some(redraw_in),
        }
    }

    /// A title under the pointer since `start`, sliding at the time returned.
    fn sliding(start: Instant) -> (TitleScroll, Instant) {
        let mut scroll = TitleScroll::default();
        assert_eq!(scroll.frame(start, POINTED), rest(AT_START));
        let now = start + AT_START + TRAVEL / 2;
        assert_eq!(scroll.frame(now, POINTED).place, TitlePlace::Slid(40.));
        (scroll, now)
    }

    /// F567: a title that fits never slides, whatever happens to its row.
    #[test]
    fn a_title_that_fits_stays_still() {
        let start = Instant::now();
        for overflow in [0., -20., f32::NAN, f32::INFINITY] {
            let scene = TitleScene {
                overflow,
                ..POINTED
            };
            let mut scroll = TitleScroll::default();
            for after in [Duration::ZERO, AT_START, AT_START + TRAVEL] {
                assert_eq!(scroll.frame(start + after, scene), TitleFrame::STILL);
                assert!(!scene.can_slide() || overflow.is_infinite());
            }
        }
    }

    /// X153: one second at the start, 40 points a second, a second and a half
    /// at the end, then again; checked on both sides of each change.
    #[test]
    fn it_waits_slides_stops_and_starts_again() {
        let start = Instant::now();
        let mut scroll = TitleScroll::default();
        let mut at = |after: Duration| scroll.frame(start + after, POINTED);
        assert_eq!(at(Duration::ZERO), rest(AT_START));
        assert_eq!(at(AT_START - TICK), rest(TICK));
        let first = at(AT_START);
        assert_eq!(
            (first.place, first.redraw_in),
            (TitlePlace::Slid(0.), Some(STEP))
        );
        assert_eq!(at(AT_START + TRAVEL / 2).place, TitlePlace::Slid(40.));
        let end = AT_START + TRAVEL;
        // The last step does not go beyond the end.
        assert_eq!(at(end - TICK).redraw_in, Some(TICK));
        let stopped = at(end);
        assert_eq!(
            (stopped.place, stopped.redraw_in),
            (TitlePlace::Slid(80.), Some(AT_END))
        );
        assert_eq!(at(end + AT_END - TICK).place, TitlePlace::Slid(80.));
        assert_eq!(at(end + AT_END), rest(AT_START));
        let again = end + AT_END + AT_START + TRAVEL / 2;
        assert_eq!(at(again).place, TitlePlace::Slid(40.));
    }

    /// Followed as it asks, it draws thirty times a second at most while it
    /// slides, and once for each of its two stops.
    #[test]
    fn it_asks_for_thirty_draws_a_second_at_most() {
        let start = Instant::now();
        let mut scroll = TitleScroll::default();
        let (mut now, mut draws) = (start, 0);
        while now < start + AT_START + TRAVEL + AT_END {
            let next = scroll.frame(now, POINTED).redraw_in.expect("it slides");
            assert!(next > Duration::ZERO);
            now += next;
            draws += 1;
        }
        assert!((60..=62).contains(&draws), "{draws} draws");
    }

    /// F567: the pointer leaves the row: the title is at rest at once, asks for
    /// nothing, and waits again when the pointer comes back.
    #[test]
    fn nothing_slides_without_the_pointer() {
        let (mut scroll, now) = sliding(Instant::now());
        let away = TitleScene {
            pointed: false,
            ..POINTED
        };
        assert_eq!(scroll.frame(now, away), TitleFrame::STILL);
        assert_eq!(scroll.frame(now + TICK, POINTED), rest(AT_START));
    }

    /// F567: nothing slides while a row is dragged, even under the pointer.
    #[test]
    fn nothing_slides_during_a_drag() {
        let (mut scroll, now) = sliding(Instant::now());
        let dragging = TitleScene {
            dragging: true,
            ..POINTED
        };
        assert_eq!(scroll.frame(now, dragging), TitleFrame::STILL);
        assert_eq!(scroll.frame(now + TRAVEL, dragging), TitleFrame::STILL);
        let dropped = now + TRAVEL + TICK;
        assert_eq!(scroll.frame(dropped, POINTED), rest(AT_START));
    }

    /// F567: the setting of the system changes while a title slides, both ways.
    #[test]
    fn fewer_animations_stop_it_at_once() {
        let (mut scroll, now) = sliding(Instant::now());
        let reduced = TitleScene {
            motion: MotionPreference::Reduced,
            ..POINTED
        };
        assert_eq!(scroll.frame(now, reduced), TitleFrame::STILL);
        assert_eq!(scroll.frame(now + TRAVEL, reduced), TitleFrame::STILL);
        let back = now + TRAVEL + TICK;
        assert_eq!(scroll.frame(back, POINTED), rest(AT_START));
    }

    /// The item under the pointer goes away while its title slides: the next
    /// one, there in its turn, has its own time.
    #[test]
    fn the_item_after_a_removed_one_starts_from_its_start() {
        let (removed, now) = sliding(Instant::now());
        let mut next = TitleScroll::default();
        assert_ne!(next, removed);
        assert_eq!(next.frame(now, POINTED), rest(AT_START));
        let slid = next.frame(now + AT_START + TRAVEL / 2, POINTED);
        assert_eq!(slid.place, TitlePlace::Slid(40.));
    }

    /// The column gets another width: the title starts again.
    #[test]
    fn another_width_starts_again() {
        let (mut scroll, now) = sliding(Instant::now());
        let narrower = TitleScene {
            overflow: 120.,
            ..POINTED
        };
        assert_eq!(scroll.frame(now, narrower), rest(AT_START));
    }
}

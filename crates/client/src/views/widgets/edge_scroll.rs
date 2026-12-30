//! A list that scrolls by itself while something is dragged near one of its
//! ends, or beyond (F562, F581): the last row of a long list becomes the first
//! in one gesture.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use disvoice_client_core::app::scroll_speed;
use gpui::{App, Pixels, ScrollHandle, Window, point, px};

use crate::theme;

/// Longest time counted between two frames of a list that scrolls: a late frame
/// does not make it leap.
const LONGEST_FRAME: Duration = Duration::from_millis(50);

/// Scroll of a list under a drag, kept between two draws.
#[derive(Clone, Default)]
pub(crate) struct EdgeScroll(Rc<State>);

#[derive(Default)]
struct State {
    list: ScrollHandle,
    /// Height of the pointer during the gesture.
    pointer: Cell<Pixels>,
    /// Last frame of the list scrolling by itself.
    scrolled_at: Cell<Option<Instant>>,
}

impl EdgeScroll {
    pub(crate) fn of(list: ScrollHandle) -> Self {
        Self(Rc::new(State {
            list,
            ..State::default()
        }))
    }

    /// The list.
    pub(crate) fn list(&self) -> &ScrollHandle {
        &self.0.list
    }

    /// The pointer is at this height with what is dragged, anywhere in the
    /// window.
    pub(crate) fn follow(&self, pointer: Pixels, window: &mut Window, cx: &App) {
        self.0.pointer.set(pointer);
        if self.0.scrolled_at.get().is_none() && self.speed(cx) != 0. {
            self.0.scrolled_at.set(Some(Instant::now()));
            self.next_frame(window);
        }
    }

    /// Goes on by itself: the pointer may stay where it is.
    fn next_frame(&self, window: &mut Window) {
        let scroll = self.clone();
        window.on_next_frame(move |window, cx| {
            if scroll.frame(Instant::now(), cx) {
                window.refresh();
                scroll.next_frame(window);
            }
        });
    }

    /// One frame of the list scrolling by itself; `false`: it stops.
    pub(crate) fn frame(&self, now: Instant, cx: &App) -> bool {
        let since = self.0.scrolled_at.take().unwrap_or(now);
        let elapsed = now.duration_since(since).min(LONGEST_FRAME);
        let speed = self.speed(cx);
        let goes_on = speed != 0. && self.by(px(speed * elapsed.as_secs_f32()));
        if goes_on {
            self.0.scrolled_at.set(Some(now));
        }
        goes_on
    }

    /// Nothing once what is dragged is let go, nor away from both ends.
    fn speed(&self, cx: &App) -> f32 {
        if !cx.has_active_drag() {
            return 0.;
        }
        let list = self.0.list.bounds();
        let edge = theme::current(cx).space.x5l.min(list.size.height / 4.);
        let (top, bottom) = (list.top() + edge, list.bottom() - edge);
        scroll_speed(self.0.pointer.get().into(), top.into(), bottom.into())
    }

    /// Scrolls by `step`, downwards if positive; `false` at the end.
    pub(crate) fn by(&self, step: Pixels) -> bool {
        let list = &self.0.list;
        let from = list.offset();
        let to = (from.y - step)
            .max(-list.max_offset().height)
            .min(Pixels::ZERO);
        list.set_offset(point(from.x, to));
        to != from.y
    }
}

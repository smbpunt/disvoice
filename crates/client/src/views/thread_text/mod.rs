//! Text selected in the thread (F560): what the thread list, the messages it
//! draws and the root share of it. Which text is selected and what is copied
//! are decided by `client-core` ([`ThreadSelection`]); here, the points of
//! the window become places in the texts, from what the last draw painted.

mod element;
mod gestures;
mod inks;

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_client_core::app::{
    MessageId, MessageView, Pointed, Press, PressedOn, Release, ShownThread, TextPlace,
    ThreadSelection, scroll_speed, text_at_height, without_hidden,
};
use gpui::{App, Bounds, ClipboardItem, Pixels, Point, px};

use super::rich_text::Target;
use crate::chat_list::ThreadScroll;
use element::Shaped;
pub(crate) use element::ThreadPart;
pub(crate) use gestures::selectable;

/// Longest time counted between two frames of a thread that scrolls under
/// the selection: a late frame does not make it leap.
const LONGEST_FRAME: Duration = Duration::from_millis(50);

/// A text of the thread as painted by the last draw. Only what was painted
/// is here: the list also measures messages it does not place.
struct Painted {
    message: MessageId,
    /// Place of the text in the reference text of the message.
    start: usize,
    bounds: Bounds<Pixels>,
    shaped: Rc<Shaped>,
    /// Rectangles that click, and what each does.
    targets: Vec<(Bounds<Pixels>, usize, Target)>,
}

impl Painted {
    /// What is nearest to a point of the window.
    fn pointed(&self, at: Point<Pixels>) -> Pointed {
        let (rows, at) = (self.shaped.rows(), at - self.bounds.origin);
        Pointed {
            message: self.message,
            edge: self.start + rows.edge_at(at),
            character: self.start + rows.character_at(at),
        }
    }

    /// What clicks at this point, and where it starts in the message.
    fn target(&self, at: Point<Pixels>) -> Option<(TextPlace, Target)> {
        let (_, start, target) = self.targets.iter().find(|(quad, ..)| quad.contains(&at))?;
        let place = TextPlace {
            message: self.message,
            offset: self.start + start,
        };
        Some((place, target.clone()))
    }
}

#[derive(Default)]
struct Shared {
    selection: RefCell<ThreadSelection>,
    thread: RefCell<Option<ShownThread>>,
    /// In the order of the screen.
    painted: RefCell<Vec<Painted>>,
    /// What the button was pressed on, if it clicks.
    pressed: Cell<Option<TextPlace>>,
    pointer: Cell<Point<Pixels>>,
    /// Last frame of the thread scrolling under the selection.
    scrolled_at: Cell<Option<Instant>>,
    menu_open: Cell<bool>,
}

impl Shared {
    fn messages(&self) -> Arc<[MessageView]> {
        let thread = self.thread.borrow();
        let messages = thread.as_ref().map(|thread| Arc::clone(thread.messages()));
        messages.unwrap_or_default()
    }
}

/// Selection of the thread, and the texts painted.
#[derive(Clone, Default)]
pub(crate) struct ThreadText(Rc<Shared>);

impl ThreadText {
    /// The screen now shows `new`.
    pub(crate) fn follow(&self, new: Option<ShownThread>, menu_open: bool) {
        let mut thread = self.0.thread.borrow_mut();
        let mut selection = self.0.selection.borrow_mut();
        selection.follow(thread.as_ref(), new.as_ref());
        *thread = new;
        self.0.menu_open.set(menu_open);
    }

    /// The selected text, if there is some.
    pub(crate) fn copied(&self) -> Option<String> {
        self.0.selection.borrow().copied(&self.0.messages())
    }

    /// Puts the selected text on the clipboard; `false` if there is none.
    pub(crate) fn copy(&self, cx: &App) -> bool {
        let copied = self.copied();
        let found = copied.is_some();
        if let Some(text) = copied {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        found
    }

    /// Ranges to highlight in a text of `len` bytes that starts at `start`
    /// in the message, `hidden` left out, all from the start of the text.
    pub(crate) fn highlighted(
        &self,
        message: MessageId,
        (start, len): (usize, usize),
        hidden: &[Range<usize>],
    ) -> Vec<Range<usize>> {
        let Some(range) = self.0.selection.borrow().range_in(message) else {
            return Vec::new();
        };
        let local = range.start.saturating_sub(start)..range.end.saturating_sub(start).min(len);
        without_hidden(local, hidden)
    }

    /// The thread is about to be painted again.
    fn repaint(&self) {
        self.0.painted.borrow_mut().clear();
    }

    fn painted(&self, text: Painted) {
        self.0.painted.borrow_mut().push(text);
    }

    /// Left press anywhere: the selection goes away (not under an open menu,
    /// which copies it). `true` if there was one.
    fn dismiss(&self) -> bool {
        !self.0.menu_open.get() && self.0.selection.borrow_mut().clear()
    }

    /// Left press over the thread.
    pub(crate) fn press(&self, at: Point<Pixels>, clicks: usize) {
        self.0.pressed.set(None);
        self.0.pointer.set(at);
        self.0.scrolled_at.set(None);
        let painted = self.0.painted.borrow();
        let Some((text, beside_text)) = nearest(&painted, at.y) else {
            return;
        };
        self.0.pressed.set(text.target(at).map(|(place, _)| place));
        let press = Press {
            at: (at.x.into(), at.y.into()),
            nearest: text.pointed(at),
            on: match beside_text {
                true if text.bounds.contains(&at) => PressedOn::Text,
                true => PressedOn::Beside,
                false => PressedOn::Away,
            },
            clicks,
        };
        let messages = self.0.messages();
        self.0.selection.borrow_mut().press(press, &messages);
    }

    /// The pointer moved, the button down; `true` if the thread is to be
    /// drawn again.
    pub(crate) fn drag(&self, at: Point<Pixels>, scroll: &ThreadScroll) -> bool {
        self.0.pointer.set(at);
        let changed = self.reach(scroll.viewport());
        changed || self.scroll_speed(scroll) != 0.
    }

    /// Takes the selection to the pointer, on the texts now painted.
    fn reach(&self, viewport: Bounds<Pixels>) -> bool {
        let at = self.0.pointer.get();
        // A text cut by the edge of the thread is taken up to the edge.
        let y = at.y.max(viewport.top()).min(viewport.bottom());
        let inside = Point { y, ..at };
        let painted = self.0.painted.borrow();
        let Some((text, beside_text)) = nearest(&painted, y) else {
            return false;
        };
        let messages = self.0.messages();
        self.0.selection.borrow_mut().drag(
            (at.x.into(), at.y.into()),
            text.pointed(inside),
            beside_text,
            &messages,
        )
    }

    fn scroll_speed(&self, scroll: &ThreadScroll) -> f32 {
        if !self.0.selection.borrow().is_dragging() {
            return 0.;
        }
        let viewport = scroll.viewport();
        let y = self.0.pointer.get().y;
        scroll_speed(y.into(), viewport.top().into(), viewport.bottom().into())
    }

    /// Frame after a draw, the button down: the pointer may be over other
    /// texts without having moved (wheel), and beyond an edge the thread
    /// scrolls. `true` if the thread is to be drawn again.
    pub(crate) fn frame(&self, scroll: &ThreadScroll, now: Instant) -> bool {
        if !self.is_held() {
            return false;
        }
        let changed = self.reach(scroll.viewport());
        let speed = self.scroll_speed(scroll);
        if speed == 0. {
            self.0.scrolled_at.set(None);
            return changed;
        }
        let since = self.0.scrolled_at.replace(Some(now));
        let elapsed = since.map_or(Duration::ZERO, |last| now.duration_since(last));
        let step = speed * elapsed.min(LONGEST_FRAME).as_secs_f32();
        // The first frame only starts the clock.
        since.is_none() || scroll.by(px(step)) || changed
    }

    /// Is the button down, since a press on the thread?
    fn is_held(&self) -> bool {
        self.0.selection.borrow().is_held()
    }

    /// The button is up at `at`: what was clicked, if the pointer did not
    /// move and is still on what it pressed.
    pub(crate) fn release(&self, at: Point<Pixels>) -> Option<Target> {
        let pressed = self.0.pressed.take();
        let release = self.0.selection.borrow_mut().release()?;
        match release {
            Release::Drag | Release::Repeat => None,
            Release::Click => {
                let painted = self.0.painted.borrow();
                let (place, target) = painted.iter().find_map(|text| text.target(at))?;
                (Some(place) == pressed).then_some(target)
            }
        }
    }
}

/// Painted text nearest to a height, and whether it is really there.
fn nearest(painted: &[Painted], y: Pixels) -> Option<(&Painted, bool)> {
    let heights: Vec<(f32, f32)> = painted
        .iter()
        .map(|text| (text.bounds.top().into(), text.bounds.bottom().into()))
        .collect();
    let (index, beside) = text_at_height(&heights, y.into())?;
    Some((painted.get(index)?, beside))
}

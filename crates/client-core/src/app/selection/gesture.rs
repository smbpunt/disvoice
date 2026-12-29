//! Gesture that selects the text of the thread (F560): pressed, moved,
//! released. A press that does not move is a click, and what is under it
//! acts; one that moves selects, and opens nothing.

use std::ops::Range;

use disvoice_protocol::MessageId;

use super::reference::Reference;
use super::{MessageView, SelectionUnit, Span, TextPlace, ThreadSelection, text_of};

/// Distance the pointer goes, in points, before a press becomes a drag: a
/// hand that trembles on a link still opens it.
const CLICK_SLOP: f32 = 4.0;

/// Speed of the thread, in points a second, for each point the pointer is
/// beyond its edge, and its bounds.
const SPEED_PER_POINT: f32 = 12.0;
const SPEED: Range<f32> = 80.0..1600.0;

/// Left button pressed over the thread.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Press {
    /// Point of the window.
    pub at: (f32, f32),
    /// What is nearest to it in the thread.
    pub nearest: Pointed,
    /// Is there a text under it?
    pub on: PressedOn,
    /// How many presses in a row, this one included.
    pub clicks: usize,
}

/// What of the texts of the thread is nearest to the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pointed {
    /// Message.
    pub message: MessageId,
    /// Nearest edge between two characters, in its reference text.
    pub edge: usize,
    /// Start of the character under the pointer: that of the word taken by a
    /// double click, whichever half of the character it is on.
    pub character: usize,
}

/// What a press is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PressedOn {
    /// A text: several presses in a row take a word or a paragraph.
    Text,
    /// Nothing, at the height of a text.
    Beside,
    /// Something else (image, reaction): the gesture selects nothing until
    /// the pointer comes to the height of a text.
    Away,
}

/// How a gesture ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Release {
    /// The pointer did not move: what is under it acts.
    Click,
    /// One more click of a double or triple one: the first acted, this one
    /// only selects.
    Repeat,
    /// It moved: nothing is opened.
    Drag,
}

/// Gesture in progress.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Gesture {
    /// Taken by the press: a place, a word, a paragraph.
    anchor: Span,
    unit: SelectionUnit,
    pressed_at: (f32, f32),
    /// The pointer went beyond the slop.
    moved: bool,
    /// It has been at the height of a text.
    reached: bool,
    /// The press follows a click at the same place.
    repeated: bool,
}

impl Gesture {
    pub(super) fn anchor(&self) -> Span {
        self.anchor
    }
}

impl ThreadSelection {
    /// The button is pressed: the former selection goes away, a word or a
    /// paragraph is taken at once.
    pub fn press(&mut self, press: Press, messages: &[MessageView]) {
        self.clear();
        let unit = match press.on {
            PressedOn::Text => SelectionUnit::of(press.clicks),
            PressedOn::Beside | PressedOn::Away => SelectionUnit::Character,
        };
        let Some(anchor) = taken(press.nearest, unit, messages) else {
            return;
        };
        self.selected = (!anchor.is_empty()).then_some(anchor);
        self.gesture = Some(Gesture {
            anchor,
            unit,
            pressed_at: press.at,
            moved: false,
            reached: press.on != PressedOn::Away,
            repeated: press.clicks > 1 && self.clicked,
        });
    }

    /// The pointer is at `at`, the button still down, `beside_text` at the
    /// height of a text or on it. `true` if the selection changed.
    pub fn drag(
        &mut self,
        at: (f32, f32),
        nearest: Pointed,
        beside_text: bool,
        messages: &[MessageView],
    ) -> bool {
        let Some(gesture) = &mut self.gesture else {
            return false;
        };
        let (dx, dy) = (at.0 - gesture.pressed_at.0, at.1 - gesture.pressed_at.1);
        gesture.moved |= dx.hypot(dy) > CLICK_SLOP;
        gesture.reached |= beside_text;
        if !gesture.moved || !gesture.reached {
            return false;
        }
        let Some(head) = taken(nearest, gesture.unit, messages) else {
            return false;
        };
        let span = gesture.anchor.with(head);
        let selected = (!span.is_empty()).then_some(span);
        std::mem::replace(&mut self.selected, selected) != selected
    }

    /// Is a selection being dragged? The thread then scrolls when the
    /// pointer leaves it.
    pub fn is_dragging(&self) -> bool {
        self.gesture
            .is_some_and(|gesture| gesture.moved && gesture.reached)
    }

    /// Is the button down, since a press on the thread?
    pub fn is_held(&self) -> bool {
        self.gesture.is_some()
    }

    /// The button is up; `None` without a gesture.
    pub fn release(&mut self) -> Option<Release> {
        let gesture = self.gesture.take()?;
        self.clicked = !gesture.moved;
        Some(match (gesture.moved, gesture.repeated) {
            (true, _) => Release::Drag,
            (false, true) => Release::Repeat,
            (false, false) => Release::Click,
        })
    }
}

/// What `unit` takes at the pointer.
fn taken(nearest: Pointed, unit: SelectionUnit, messages: &[MessageView]) -> Option<Span> {
    let message = nearest.message;
    let text = text_of(messages, message)?;
    let offset = match unit {
        SelectionUnit::Character => nearest.edge,
        SelectionUnit::Word | SelectionUnit::Paragraph => nearest.character,
    };
    let range = Reference::of(text).unit_at(offset, unit);
    let at = |offset| TextPlace { message, offset };
    Some(Span {
        start: at(range.start),
        end: at(range.end),
    })
}

/// Text to take for a pointer at height `y`, among the drawn texts given by
/// their top and bottom, and whether it is really at this height: otherwise
/// the nearest one, above or below.
pub fn text_at_height(texts: &[(f32, f32)], y: f32) -> Option<(usize, bool)> {
    let away = |(top, bottom): (f32, f32)| (top - y).max(y - bottom).max(0.0);
    let nearest = texts
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| away(**a).total_cmp(&away(**b)))?;
    Some((nearest.0, away(*nearest.1) == 0.0))
}

/// Speed at which the thread scrolls under a selection whose pointer is at
/// `y`, in points a second: none between its `top` and its `bottom`, upwards
/// (negative) above it, faster when the pointer is further.
pub fn scroll_speed(y: f32, top: f32, bottom: f32) -> f32 {
    let speed = |away: f32| (away * SPEED_PER_POINT).clamp(SPEED.start, SPEED.end);
    if y < top {
        -speed(top - y)
    } else if y > bottom {
        speed(y - bottom)
    } else {
        0.0
    }
}

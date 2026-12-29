//! Text selected in the thread of the chat (F560), as on a web page: from
//! which place to which place, in which order, what is highlighted and what
//! is copied. Pure: the interface says which place of which message is under
//! the pointer, draws the highlighted ranges and puts the copy on the
//! clipboard. The selection stays in the interface, next to the drawing: the
//! engine publishes no screen for a pointer that moves.

mod gesture;
mod reference;
mod shown;

use std::ops::Range;

use disvoice_protocol::MessageId;

pub use gesture::{Pointed, Press, PressedOn, Release, scroll_speed, text_at_height};
pub use reference::{part_starts, without_hidden};
pub use shown::ShownThread;

use super::view::{MessageView, RichText};
use gesture::Gesture;
use reference::Reference;

/// A place in the text of a message: a byte of its reference text, in which
/// the drawn texts follow one another ([`part_starts`]). In the order of the
/// thread: an older message comes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TextPlace {
    /// Message.
    pub message: MessageId,
    /// Byte of its reference text.
    pub offset: usize,
}

/// What a gesture takes at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionUnit {
    /// Press and drag.
    Character,
    /// Double click.
    Word,
    /// Triple click: the line as written, up to its line breaks.
    Paragraph,
}

impl SelectionUnit {
    /// Unit of a press that is the `clicks`th in a row.
    fn of(clicks: usize) -> Self {
        match clicks {
            0 | 1 => Self::Character,
            2 => Self::Word,
            _ => Self::Paragraph,
        }
    }
}

/// From a place to another, the first one before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    start: TextPlace,
    end: TextPlace,
}

impl Span {
    fn is_empty(self) -> bool {
        self.start == self.end
    }

    /// The part of the thread that holds both.
    fn with(self, other: Self) -> Self {
        Self {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }
}

/// Text selected in the shown thread, and the gesture that selects it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThreadSelection {
    /// Never empty.
    selected: Option<Span>,
    gesture: Option<Gesture>,
    /// The last gesture was a click.
    clicked: bool,
}

impl ThreadSelection {
    /// Removes the selection and ends the gesture; `true` if something was
    /// highlighted.
    pub fn clear(&mut self) -> bool {
        self.gesture = None;
        self.selected.take().is_some()
    }

    /// Selected range of the reference text of a message, without the end of
    /// the text: `usize::MAX` where the selection goes on in the next message.
    pub fn range_in(&self, message: MessageId) -> Option<Range<usize>> {
        let Span { start, end } = self.selected?;
        if message < start.message || message > end.message {
            return None;
        }
        let from = if message == start.message {
            start.offset
        } else {
            0
        };
        let to = if message == end.message {
            end.offset
        } else {
            usize::MAX
        };
        (from < to).then_some(from..to)
    }

    /// The selected text of the thread, as highlighted: the texts of several
    /// messages are on lines of their own, without the names; a message
    /// without selected text (images only, spoiler not revealed) takes no
    /// line. `None` if there is nothing to copy.
    pub fn copied(&self, messages: &[MessageView]) -> Option<String> {
        let texts: Vec<String> = messages
            .iter()
            .filter_map(|message| {
                let range = self.range_in(message.id)?;
                let copied = Reference::of(&message.text).copied(range);
                (!copied.is_empty()).then_some(copied)
            })
            .collect();
        (!texts.is_empty()).then(|| texts.join("\n"))
    }

    /// The screen goes from the thread `old` to `new`: the selection and its
    /// gesture go away with their thread, and do not come back with it. In
    /// the same one, they do if the text of the first or of the last message
    /// is no longer the same, or no longer there. `true` if something was
    /// highlighted and no longer is.
    pub fn follow(&mut self, old: Option<&ShownThread>, new: Option<&ShownThread>) -> bool {
        match (old, new) {
            (Some(old), Some(new)) if old.same_place(new) => {
                self.follow_messages(&old.messages, &new.messages)
            }
            (Some(_) | None, Some(_) | None) => self.clear(),
        }
    }

    fn follow_messages(&mut self, old: &[MessageView], new: &[MessageView]) -> bool {
        let ends = self.selected.map(|span| [span.start, span.end]);
        let held = self.gesture.as_ref().map(Gesture::anchor);
        let kept = ends
            .into_iter()
            .chain(held.map(|span| [span.start, span.end]))
            .flatten()
            .all(|place| {
                let before = text_of(old, place.message);
                before.is_some() && before == text_of(new, place.message)
            });
        !kept && self.clear()
    }
}

/// Text of a message of the thread, whose messages are in order.
fn text_of(messages: &[MessageView], id: MessageId) -> Option<&RichText> {
    let at = messages.binary_search_by_key(&id, |message| message.id);
    at.ok()
        .and_then(|at| messages.get(at))
        .map(|message| &message.text)
}

#[cfg(test)]
mod tests;

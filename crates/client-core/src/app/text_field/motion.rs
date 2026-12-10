//! Cursor moves, selection and erasing of a text field: by grapheme
//! (arrows, Backspace, Delete), by word, line or the whole text (F225),
//! and by clicks (double click: word, triple click: line).

use super::history::EditKind;
use super::units::{
    line_end, line_start, next_word_end, next_word_start, previous_word_start, word_at,
};
use super::{Echo, TextField};

/// Where a move by word, line or text takes the cursor (F225). Lines are
/// written lines, not wrapped ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// Start of the previous word (⌥←, Ctrl+← on Windows).
    WordStart,
    /// End of the next word (⌥→ on macOS).
    WordEnd,
    /// Start of the next word, blanks before it included (Ctrl+→ on
    /// Windows).
    NextWordStart,
    /// Start of the line (⌘←, Home).
    LineStart,
    /// End of the line (⌘→, End).
    LineEnd,
    /// Start of the text (⌘↑, Ctrl+Home).
    TextStart,
    /// End of the text (⌘↓, Ctrl+End).
    TextEnd,
}

impl Motion {
    fn forward(self) -> bool {
        match self {
            Motion::WordEnd | Motion::NextWordStart | Motion::LineEnd | Motion::TextEnd => true,
            Motion::WordStart | Motion::LineStart | Motion::TextStart => false,
        }
    }
}

impl TextField {
    /// Left arrow: start of the selection, or previous grapheme.
    pub fn move_left(&mut self) {
        let target = if self.selection.is_empty() {
            self.previous_boundary(self.cursor())
        } else {
            self.selection.start
        };
        self.move_to(target);
    }

    /// Right arrow: end of the selection, or next grapheme.
    pub fn move_right(&mut self) {
        let target = if self.selection.is_empty() {
            self.next_boundary(self.cursor())
        } else {
            self.selection.end
        };
        self.move_to(target);
    }

    /// Shift + left arrow.
    pub fn select_left(&mut self) {
        self.select_to(self.previous_boundary(self.cursor()));
    }

    /// Shift + right arrow.
    pub fn select_right(&mut self) {
        self.select_to(self.next_boundary(self.cursor()));
    }

    /// Select all.
    pub fn select_all(&mut self) {
        self.move_to(0);
        self.select_to(self.text.len());
    }

    /// Moves the cursor by `motion`, from the side of the selection it
    /// goes towards; the selection is dropped.
    pub fn jump(&mut self, motion: Motion) {
        let from = match (self.selection.is_empty(), motion.forward()) {
            (true, _) => self.cursor(),
            (false, true) => self.selection.end,
            (false, false) => self.selection.start,
        };
        self.move_to(self.target(motion, from));
    }

    /// With Shift: extends the selection by `motion`.
    pub fn select_through(&mut self, motion: Motion) {
        self.select_to(self.target(motion, self.cursor()));
    }

    /// Erases the selection, or from the cursor to where `motion` goes
    /// (⌥⌫, ⌘⌫, Ctrl+Delete…); where it goes nowhere (a line's edge), the
    /// grapheme on that side goes instead. One undo step.
    pub fn erase(&mut self, motion: Motion) {
        if !self.selection.is_empty() {
            self.erase_selection();
            return;
        }
        let cursor = self.cursor();
        let target = self.target(motion, cursor);
        let range = match (target == cursor, motion.forward()) {
            (true, true) => cursor..self.next_boundary(cursor),
            (true, false) => self.previous_boundary(cursor)..cursor,
            (false, true) => cursor..target,
            (false, false) => target..cursor,
        };
        self.edit(range, "", EditKind::Alone);
    }

    /// Erases the selection, or the grapheme before the cursor.
    pub fn backspace(&mut self) {
        if self.selection.is_empty() {
            let cursor = self.cursor();
            let range = self.previous_boundary(cursor)..cursor;
            self.edit(range, "", EditKind::ErasingBackward);
        } else {
            self.erase_selection();
        }
    }

    /// Erases the selection, or the grapheme after the cursor.
    pub fn delete(&mut self) {
        if self.selection.is_empty() {
            let cursor = self.cursor();
            let range = cursor..self.next_boundary(cursor);
            self.edit(range, "", EditKind::ErasingForward);
        } else {
            self.erase_selection();
        }
    }

    /// Click number `clicks` of a series at `offset`: the cursor goes
    /// there, a double click selects the word, a triple click the line.
    /// In a masked field, both select the whole field.
    pub fn click(&mut self, offset: usize, clicks: usize) {
        let offset = self.clamp(offset);
        let range = match (clicks, self.echo) {
            (0 | 1, _) => offset..offset,
            (_, Echo::Masked) => 0..self.text.len(),
            (2, Echo::Plain) => word_at(&self.text, offset),
            (_, Echo::Plain) => line_start(&self.text, offset)..line_end(&self.text, offset),
        };
        self.move_to(range.start);
        self.select_to(range.end);
    }

    /// Places the cursor (brought back on a valid boundary).
    pub fn move_to(&mut self, offset: usize) {
        let offset = self.clamp(offset);
        self.collapse(offset);
        self.history.seal();
    }

    /// Extends the selection to `offset`.
    pub fn select_to(&mut self, offset: usize) {
        let offset = self.clamp(offset);
        if self.reversed {
            self.selection.start = offset;
        } else {
            self.selection.end = offset;
        }
        if self.selection.end < self.selection.start {
            self.reversed = !self.reversed;
            self.selection = self.selection.end..self.selection.start;
        }
        self.history.seal();
    }

    /// Where `motion` goes from `from`. A masked field is one word.
    fn target(&self, motion: Motion, from: usize) -> usize {
        let text = self.text.as_str();
        match (motion, self.echo) {
            (Motion::WordStart, Echo::Masked) | (Motion::TextStart, _) => 0,
            (Motion::WordEnd | Motion::NextWordStart, Echo::Masked) | (Motion::TextEnd, _) => {
                text.len()
            }
            (Motion::WordStart, Echo::Plain) => previous_word_start(text, from),
            (Motion::WordEnd, Echo::Plain) => next_word_end(text, from),
            (Motion::NextWordStart, Echo::Plain) => next_word_start(text, from),
            (Motion::LineStart, _) => line_start(text, from),
            (Motion::LineEnd, _) => line_end(text, from),
        }
    }
}

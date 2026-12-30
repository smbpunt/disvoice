//! Editing of a text field, on one line or several (chat composer, F197):
//! content, cursor, selection, text being composed (input methods) and
//! undo history (F225), as pure logic. The interface only turns keys and
//! clicks into calls on this type, then draws the result.
//!
//! Positions are UTF-8 byte offsets on grapheme boundaries; the `*_utf16`
//! methods serve the system input methods, which count UTF-16 units.

mod cleaning;
mod history;
mod motion;
mod positions;
pub(super) mod units;

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use super::field_text::Rewrite;
use super::focus::FocusArrival;
use super::view::FieldView;
pub(crate) use cleaning::multiline;
use history::{Caret, Edit, EditKind, History};
pub use motion::Motion;
use positions::utf8_offset;

/// Lines a field accepts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Lines {
    /// One: an inserted line break becomes a space.
    #[default]
    Single,
    /// Several (F197): line breaks are kept, Windows ones turned into
    /// `\n`, other control characters dropped.
    Multiple,
}

/// How the field shows its text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Echo {
    #[default]
    Plain,
    /// Password: hidden, and the whole field counts as one word, so that
    /// moving by word reveals nothing (F225).
    Masked,
}

/// Text before a keyboard composition started, so that the composition
/// makes a single undo step once committed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Composing {
    text: String,
    caret: Caret,
}

/// Editable text field, on one line or several.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextField {
    text: String,
    selection: Range<usize>,
    /// The cursor is at the start of the selection (selected leftwards).
    reversed: bool,
    /// Text being composed (dead keys, input methods).
    marked: Option<Range<usize>>,
    /// Most characters; input past it is cut.
    max_chars: Option<usize>,
    lines: Lines,
    echo: Echo,
    history: History,
    composing: Option<Composing>,
}

impl TextField {
    /// Empty field, limited to `max_chars` characters if given.
    pub fn new(max_chars: Option<usize>) -> Self {
        Self {
            max_chars,
            ..Self::default()
        }
    }

    /// Takes at most `max_chars` characters from now on: one field serves
    /// several names (F568).
    pub fn limit_to(&mut self, max_chars: Option<usize>) {
        self.max_chars = max_chars;
    }

    /// Empty field on several lines (F197), limited to `max_chars`
    /// characters if given.
    pub fn multiline(max_chars: Option<usize>) -> Self {
        Self {
            max_chars,
            lines: Lines::Multiple,
            ..Self::default()
        }
    }

    /// The same field, masked (password): it is one single word (F225).
    pub fn with_mask(self) -> Self {
        Self {
            echo: Echo::Masked,
            ..self
        }
    }

    /// Does the field take several lines?
    pub fn is_multiline(&self) -> bool {
        self.lines == Lines::Multiple
    }

    /// Content.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Replaces the whole content, cursor at the end; the undo history
    /// starts afresh.
    pub fn set_text(&mut self, text: &str) {
        self.text = self.fitted(text);
        self.selection = self.text.len()..self.text.len();
        self.reversed = false;
        self.marked = None;
        self.composing = None;
        self.history.clear();
    }

    /// Takes the text the model wrote (`view.revision` is newer than the
    /// one applied), with the cursor and selection it asks for. A reset
    /// starts the undo history afresh; an edit is one undo step.
    pub fn sync(&mut self, view: &FieldView) {
        let before = self.caret();
        match view.rewrite {
            Rewrite::Reset => self.set_text(&view.text),
            Rewrite::Edit => {
                self.finish_composition();
                let new = self.fitted(&view.text);
                let edit = Edit::between(&self.text, &new);
                self.text = new;
                self.move_to(self.text.len());
                self.marked = None;
                self.place(view.anchor, view.cursor);
                if let Some(edit) = edit {
                    self.history
                        .record(edit, EditKind::Alone, before, self.caret());
                }
                return;
            }
        }
        self.place(view.anchor, view.cursor);
    }

    /// Selection (empty: a plain cursor).
    pub fn selection(&self) -> Range<usize> {
        self.selection.clone()
    }

    /// Cursor position.
    pub fn cursor(&self) -> usize {
        if self.reversed {
            self.selection.start
        } else {
            self.selection.end
        }
    }

    /// Text being composed, to underline.
    pub fn marked(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    /// Selected text.
    pub fn selected_text(&self) -> &str {
        &self.text[self.selection.clone()]
    }

    /// The focus reaches the field: by Tab, its whole value is selected,
    /// so that typing replaces it (F276); placed by the application or
    /// empty, the field is left as it is.
    pub fn arrive(&mut self, arrival: FocusArrival) {
        match arrival {
            FocusArrival::Tab | FocusArrival::Opened if !self.text.is_empty() => self.select_all(),
            FocusArrival::Tab | FocusArrival::Opened | FocusArrival::Placed => {}
        }
    }

    /// Replaces a UTF-16 range (failing that the composed text, failing
    /// that the selection) with typed `new_text`; the cursor follows it.
    /// Ends a composition in progress as one undo step.
    pub fn replace(&mut self, range_utf16: Option<Range<usize>>, new_text: &str) {
        let range = self.target_range(range_utf16);
        if self.composing.is_some() {
            let inserted = self.splice(range.clone(), new_text);
            self.collapse(range.start + inserted);
            self.marked = None;
            self.finish_composition();
        } else {
            self.edit(range, new_text, EditKind::Typing);
        }
    }

    /// Like [`Self::replace`], but the inserted text stays composed;
    /// `selected_utf16` is the selection relative to it. Nothing reaches
    /// the undo history until the composition ends.
    pub fn replace_and_mark(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        selected_utf16: Option<Range<usize>>,
    ) {
        let range = self.target_range(range_utf16);
        if self.composing.is_none() {
            self.composing = Some(Composing {
                text: self.text.clone(),
                caret: self.caret(),
            });
        }
        let inserted = self.splice(range.clone(), new_text);
        let start = range.start;
        self.marked = (inserted > 0).then(|| start..start + inserted);
        let inserted_text = &self.text[start..start + inserted];
        self.selection = match selected_utf16 {
            Some(relative) => {
                start + utf8_offset(inserted_text, relative.start)
                    ..start + utf8_offset(inserted_text, relative.end)
            }
            None => start + inserted..start + inserted,
        };
        self.reversed = false;
        // Composition given up (marked text emptied): it ends here, so that
        // undo works again at once.
        if inserted == 0 {
            self.finish_composition();
        }
    }

    /// End of the composition: the composed text becomes plain text.
    pub fn unmark(&mut self) {
        self.marked = None;
        self.finish_composition();
    }

    /// Pastes `text` in place of the selection: one undo step.
    pub fn paste(&mut self, text: &str) {
        self.edit(self.selection.clone(), text, EditKind::Alone);
    }

    /// Erases the selection (cut): one undo step.
    pub fn erase_selection(&mut self) {
        self.edit(self.selection.clone(), "", EditKind::Alone);
    }

    /// Undoes the last step (⌘Z, Ctrl+Z); `false` if there was none or a
    /// composition is in progress.
    pub fn undo(&mut self) -> bool {
        if self.composing.is_some() {
            return false;
        }
        let caret = self.history.undo(&mut self.text);
        self.restore(caret)
    }

    /// Redoes the last undone step (⇧⌘Z, Ctrl+Y); `false` if there was
    /// none or a composition is in progress.
    pub fn redo(&mut self) -> bool {
        if self.composing.is_some() {
            return false;
        }
        let caret = self.history.redo(&mut self.text);
        self.restore(caret)
    }

    /// Replaces `range` with what fits of `new_text`, cursor after it, and
    /// records the change as a `kind` undo step.
    fn edit(&mut self, range: Range<usize>, new_text: &str, kind: EditKind) {
        self.finish_composition();
        let before = self.caret();
        let removed = self.text[range.clone()].to_owned();
        let inserted = self.splice(range.clone(), new_text);
        let at = range.start;
        self.collapse(at + inserted);
        self.marked = None;
        let edit = Edit {
            at,
            removed,
            inserted: self.text[at..at + inserted].to_owned(),
        };
        self.history.record(edit, kind, before, self.caret());
    }

    /// Records a finished composition as one typing step, from the text
    /// before it started.
    fn finish_composition(&mut self) {
        if let Some(composing) = self.composing.take()
            && let Some(edit) = Edit::between(&composing.text, &self.text)
        {
            self.history
                .record(edit, EditKind::Typing, composing.caret, self.caret());
        }
    }

    /// Selection after undo or redo; `false` without one.
    fn restore(&mut self, caret: Option<Caret>) -> bool {
        let Some(caret) = caret else {
            return false;
        };
        let (start, end) = (
            self.clamp(caret.selection.start),
            self.clamp(caret.selection.end),
        );
        self.selection = start..end.max(start);
        self.reversed = caret.reversed;
        true
    }

    /// Selection asked by the model: `anchor` to `cursor`, or a plain
    /// cursor; unchanged without a cursor.
    fn place(&mut self, anchor: Option<usize>, cursor: Option<usize>) {
        match (anchor, cursor) {
            (Some(anchor), Some(cursor)) => {
                self.move_to(anchor);
                self.select_to(cursor);
            }
            (None, Some(cursor)) => self.move_to(cursor),
            (_, None) => {}
        }
    }

    fn caret(&self) -> Caret {
        Caret {
            selection: self.selection.clone(),
            reversed: self.reversed,
        }
    }

    fn collapse(&mut self, at: usize) {
        self.selection = at..at;
        self.reversed = false;
    }

    fn target_range(&self, range_utf16: Option<Range<usize>>) -> Range<usize> {
        range_utf16
            .map(|range| self.range_from_utf16(&range))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection.clone())
    }

    /// Replaces `range` with what fits of `new_text`; returns the inserted
    /// length.
    fn splice(&mut self, range: Range<usize>, new_text: &str) -> usize {
        let removed = self.text[range.clone()].chars().count();
        let new_text = self.clean(new_text);
        let fitted = self.fit(&new_text, removed).to_owned();
        self.text.replace_range(range, &fitted);
        fitted.len()
    }

    fn clamp(&self, offset: usize) -> usize {
        let offset = offset.min(self.text.len());
        if self.text.is_char_boundary(offset) {
            offset
        } else {
            self.previous_boundary(offset)
        }
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.text
            .grapheme_indices(true)
            .rev()
            .find_map(|(index, _)| (index < offset).then_some(index))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.text
            .grapheme_indices(true)
            .find_map(|(index, _)| (index > offset).then_some(index))
            .unwrap_or(self.text.len())
    }
}

#[cfg(test)]
mod tests;

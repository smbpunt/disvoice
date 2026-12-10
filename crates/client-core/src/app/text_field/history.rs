//! Undo history of one text field (F225): bounded, with a run of typing
//! or of erasing grouped into one step. Each step keeps only what changed
//! (the replaced text and its replacement), never a copy of the field.

use std::collections::VecDeque;
use std::ops::Range;

/// Steps kept at most; past that, the oldest is forgotten.
pub(crate) const MAX_STEPS: usize = 100;

/// Selection of the field before or after a step, restored with it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Caret {
    pub(crate) selection: Range<usize>,
    pub(crate) reversed: bool,
}

/// How an edit was made, which decides whether it joins the step before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditKind {
    /// Typed text, keyboard composition included.
    Typing,
    /// Backspace, one grapheme at a time.
    ErasingBackward,
    /// Forward delete, one grapheme at a time.
    ErasingForward,
    /// A step of its own: paste, cut, word or line erased, change made by
    /// the application (toolbar button, completion, emoji).
    Alone,
}

/// `removed` at `at` was replaced by `inserted`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Edit {
    pub(crate) at: usize,
    pub(crate) removed: String,
    pub(crate) inserted: String,
}

impl Edit {
    /// The edit that turns `old` into `new`, from their common start and
    /// end; `None` if they are equal.
    pub(crate) fn between(old: &str, new: &str) -> Option<Edit> {
        if old == new {
            return None;
        }
        let mut prefix = common_len(old.bytes(), new.bytes());
        while !old.is_char_boundary(prefix) || !new.is_char_boundary(prefix) {
            prefix -= 1;
        }
        let room = old.len().min(new.len()) - prefix;
        let mut suffix = common_len(old.bytes().rev(), new.bytes().rev()).min(room);
        while !old.is_char_boundary(old.len() - suffix) || !new.is_char_boundary(new.len() - suffix)
        {
            suffix -= 1;
        }
        Some(Edit {
            at: prefix,
            removed: old[prefix..old.len() - suffix].to_owned(),
            inserted: new[prefix..new.len() - suffix].to_owned(),
        })
    }

    /// Folds `next`, made right after, into this edit if both belong to
    /// the same run of `kind`.
    fn absorb(&mut self, next: &Edit, kind: EditKind) -> bool {
        match kind {
            EditKind::Typing
                if next.removed.is_empty() && next.at == self.at + self.inserted.len() =>
            {
                self.inserted.push_str(&next.inserted);
                true
            }
            // A long press turns the character just typed into an accented
            // one: the run of typing goes on.
            EditKind::Typing if replaces_last_char(&self.inserted, self.at, next) => {
                self.inserted
                    .truncate(self.inserted.len() - next.removed.len());
                self.inserted.push_str(&next.inserted);
                true
            }
            EditKind::ErasingBackward
                if self.inserted.is_empty()
                    && next.inserted.is_empty()
                    && next.at + next.removed.len() == self.at =>
            {
                self.removed.insert_str(0, &next.removed);
                self.at = next.at;
                true
            }
            EditKind::ErasingForward
                if self.inserted.is_empty() && next.inserted.is_empty() && next.at == self.at =>
            {
                self.removed.push_str(&next.removed);
                true
            }
            EditKind::Typing
            | EditKind::ErasingBackward
            | EditKind::ErasingForward
            | EditKind::Alone => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Step {
    edit: Edit,
    kind: EditKind,
    before: Caret,
    after: Caret,
}

/// Steps to undo and to redo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct History {
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    /// The last step may still grow: nothing moved the cursor since.
    open: bool,
}

impl History {
    /// Records an edit made with the selection `before`, leaving `after`.
    /// It joins the last step when it continues it; redo is lost.
    pub(crate) fn record(&mut self, edit: Edit, kind: EditKind, before: Caret, after: Caret) {
        if edit.removed == edit.inserted {
            return;
        }
        self.redo.clear();
        if self.open
            && let Some(last) = self.undo.back_mut()
            && last.kind == kind
            && last.edit.absorb(&edit, kind)
        {
            last.after = after;
            return;
        }
        self.undo.push_back(Step {
            edit,
            kind,
            before,
            after,
        });
        if self.undo.len() > MAX_STEPS {
            self.undo.pop_front();
        }
        self.open = true;
    }

    /// The cursor moved: the next edit starts a step of its own.
    pub(crate) fn seal(&mut self) {
        self.open = false;
    }

    /// Forgets everything (the application emptied or replaced the field).
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Undoes the last step on `text`; the selection to restore, `None`
    /// if there is nothing to undo.
    pub(crate) fn undo(&mut self, text: &mut String) -> Option<Caret> {
        let step = self.undo.pop_back()?;
        let edit = &step.edit;
        if !swap(text, edit.at, edit.inserted.len(), &edit.removed) {
            self.clear();
            return None;
        }
        let caret = step.before.clone();
        self.redo.push(step);
        self.open = false;
        Some(caret)
    }

    /// Redoes the last undone step on `text`; the selection to restore,
    /// `None` if there is nothing to redo.
    pub(crate) fn redo(&mut self, text: &mut String) -> Option<Caret> {
        let step = self.redo.pop()?;
        let edit = &step.edit;
        if !swap(text, edit.at, edit.removed.len(), &edit.inserted) {
            self.clear();
            return None;
        }
        let caret = step.after.clone();
        self.undo.push_back(step);
        self.open = false;
        Some(caret)
    }
}

/// Replaces `len` bytes at `at` by `with`; `false`, text untouched, if
/// that range is not in the text (history out of step: never expected).
fn swap(text: &mut String, at: usize, len: usize, with: &str) -> bool {
    let range = at..at + len;
    if text.get(range.clone()).is_none() {
        return false;
    }
    text.replace_range(range, with);
    true
}

/// Does `next` replace the last character of `inserted`, typed at `at`?
fn replaces_last_char(inserted: &str, at: usize, next: &Edit) -> bool {
    next.removed.chars().count() == 1
        && inserted.ends_with(next.removed.as_str())
        && next.at + next.removed.len() == at + inserted.len()
}

/// Number of equal items at the start of both sequences.
fn common_len(a: impl Iterator<Item = u8>, b: impl Iterator<Item = u8>) -> usize {
    a.zip(b).take_while(|(x, y)| x == y).count()
}

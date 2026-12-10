//! Text of a field held by the model. The interface edits the field and
//! sends each change; the model rewrites the field only in specific cases
//! (form open, message sent, edit started) and
//! then numbers its revision, so that the interface knows when to take back
//! its text without overwriting a keystroke in progress. The field also remembers whether
//! the user modified it: a modified popup does not close on an
//! outside click (F68).

/// Counter of field rewrites by the model.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Revisions(u64);

impl Revisions {
    /// Next revision.
    pub(crate) fn next(&mut self) -> u64 {
        self.0 += 1;
        self.0
    }
}

/// Input untouched, or modified by the user.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Changes {
    /// Nothing was modified.
    #[default]
    Untouched,
    /// The user modified something.
    Modified,
}

impl Changes {
    /// Modified if either of the two inputs is.
    pub(crate) fn or(self, other: Changes) -> Changes {
        match (self, other) {
            (Changes::Untouched, Changes::Untouched) => Changes::Untouched,
            (Changes::Modified, _) | (_, Changes::Modified) => Changes::Modified,
        }
    }

    /// Modified if `modified` is true.
    pub(crate) fn when(modified: bool) -> Changes {
        if modified {
            Changes::Modified
        } else {
            Changes::Untouched
        }
    }
}

/// How the model last rewrote a field, which tells the field what to do
/// with its undo history (F225).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Rewrite {
    /// The application replaced the text (field opened, message sent,
    /// form reset): the undo history starts afresh.
    #[default]
    Reset,
    /// The user changed the text through the application (toolbar button,
    /// completion, emoji inserted): one undo step.
    Edit,
}

/// Text of a field, revision of its last rewrite by the model, and
/// modification by the user since.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FieldText {
    text: String,
    revision: u64,
    changes: Changes,
    rewrite: Rewrite,
}

impl FieldText {
    /// Field written by the model.
    pub(crate) fn written(text: &str, revisions: &mut Revisions) -> Self {
        Self {
            text: text.to_owned(),
            revision: revisions.next(),
            changes: Changes::Untouched,
            rewrite: Rewrite::Reset,
        }
    }

    /// The model rewrites the field.
    pub(crate) fn write(&mut self, text: &str, revisions: &mut Revisions) {
        *self = Self::written(text, revisions);
    }

    /// The model rewrites the field on behalf of the user (toolbar button,
    /// completion): like [`Self::write`], but undoable in one step.
    pub(crate) fn write_edit(&mut self, text: &str, revisions: &mut Revisions) {
        self.write(text, revisions);
        self.rewrite = Rewrite::Edit;
    }

    /// The user modified the field: no new revision.
    pub(crate) fn edited(&mut self, text: String) {
        self.text = text;
        self.changes = Changes::Modified;
    }

    /// The input was sent as is: the field keeps it, but it
    /// no longer counts as a modification in progress.
    pub(crate) fn accept(&mut self) {
        self.changes = Changes::Untouched;
    }

    /// Modification by the user since the last rewrite by the
    /// model.
    pub(crate) fn changes(&self) -> Changes {
        self.changes
    }

    /// Texte actuel.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Revision of the last rewrite by the model.
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    /// Kind of the last rewrite by the model.
    pub(crate) fn rewrite(&self) -> Rewrite {
        self.rewrite
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_model_writes_bump_the_revision() {
        let mut revisions = Revisions::default();
        let mut field = FieldText::written("a", &mut revisions);
        let first = field.revision();
        field.edited("ab".to_owned());
        assert_eq!((field.text(), field.revision()), ("ab", first));
        field.write("", &mut revisions);
        assert!(field.revision() > first);
    }

    /// F225: a rewrite on behalf of the user is undoable; any other one
    /// starts the undo history afresh.
    #[test]
    fn rewrites_tell_whether_they_can_be_undone() {
        let mut revisions = Revisions::default();
        let mut field = FieldText::written("a", &mut revisions);
        assert_eq!(field.rewrite(), Rewrite::Reset);
        field.write_edit("**a**", &mut revisions);
        assert_eq!((field.text(), field.rewrite()), ("**a**", Rewrite::Edit));
        field.edited("**a** b".to_owned());
        assert_eq!(field.rewrite(), Rewrite::Edit);
        field.write("", &mut revisions);
        assert_eq!(field.rewrite(), Rewrite::Reset);
    }

    /// F68: a keystroke marks the field modified; a rewrite by the
    /// model or a sent input makes it untouched.
    #[test]
    fn user_edits_mark_the_field_modified() {
        let mut revisions = Revisions::default();
        let mut field = FieldText::written("7443", &mut revisions);
        assert_eq!(field.changes(), Changes::Untouched);
        field.edited("744".to_owned());
        assert_eq!(field.changes(), Changes::Modified);
        field.accept();
        assert_eq!((field.text(), field.changes()), ("744", Changes::Untouched));
        field.edited(String::new());
        field.write("", &mut revisions);
        assert_eq!(field.changes(), Changes::Untouched);
        assert_eq!(Changes::Untouched.or(Changes::Modified), Changes::Modified);
        assert_eq!(
            Changes::Untouched.or(Changes::Untouched),
            Changes::Untouched
        );
        assert_eq!(Changes::when(false), Changes::Untouched);
    }
}

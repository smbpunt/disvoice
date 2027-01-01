//! What the two components of the lists draw (F568 to F570): a name with
//! its pencil, or its field, and what asks for two presses. A row takes
//! them from the model by its identifier; it decides nothing.

use super::super::arming::ArmTarget;
use super::super::inline_edit::EditTarget;
use super::super::model::AppModel;
use super::{FieldView, field_view};
use crate::i18n::GroupLabel;

/// The name of a row, which a pencil may change in place (F568).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameView {
    /// The name.
    pub text: String,
    /// Its pencil, for whoever may change it.
    pub pencil: Option<PencilView>,
    /// It is a field for now.
    pub editing: Option<NameFieldView>,
}

/// A pencil at the right of a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PencilView {
    /// The name it changes.
    pub target: EditTarget,
    /// Its tooltip.
    pub hint: String,
}

/// A name being changed; its text is that of
/// [`Field::Rename`](super::super::intent::Field), in [`RenameView`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameFieldView {
    /// The name it changes.
    pub target: EditTarget,
    /// Refused, and why: under the field.
    pub error: Option<String>,
}

/// The field of the name changed in place: one in the whole application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameView {
    /// What is typed.
    pub field: FieldView,
    /// Shown while it is empty, where an empty name is a choice.
    pub placeholder: String,
    /// Characters it takes at most.
    pub max_chars: usize,
}

/// What two presses take away: trash, menu entry, named button, icon and
/// text (F569, F570).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmView {
    /// What goes at the second press.
    pub target: ArmTarget,
    /// The first press is done: the next one confirms.
    pub armed: bool,
    /// Its text at rest: « Supprimer le dossier ». A trash shows none.
    pub label: String,
    /// Its text once armed: « Supprimer ? ».
    pub question: String,
    /// Its tooltip: what will be lost.
    pub hint: String,
}

impl ConfirmView {
    /// The text of the moment, for what shows one at rest.
    pub fn text(&self) -> &str {
        if self.armed {
            &self.question
        } else {
            &self.label
        }
    }
}

impl AppModel {
    /// The name of a row, `hint` its pencil's tooltip where I may change it.
    pub(super) fn name_view(
        &self,
        text: String,
        target: EditTarget,
        hint: Option<String>,
    ) -> NameView {
        let edit = self.gestures.edit.as_ref();
        let editing = edit.filter(|edit| edit.target == target);
        NameView {
            text,
            editing: editing.map(|edit| NameFieldView {
                target: edit.target.clone(),
                error: edit.refusal().map(|why| why.text(self.lang()).to_owned()),
            }),
            pencil: hint.map(|hint| PencilView { target, hint }),
        }
    }

    /// The field of the name changed in place, if there is one.
    pub(super) fn rename_view(&self) -> Option<RenameView> {
        let edit = self.gestures.edit.as_ref()?;
        let placeholder = match edit.target {
            EditTarget::Folder(_)
            | EditTarget::Place(..)
            | EditTarget::Role(..)
            | EditTarget::Gif(..)
            | EditTarget::Nickname(..)
            | EditTarget::ServerName(_) => String::new(),
            EditTarget::Group(..) => GroupLabel::NamePlaceholder.text(self.lang()).to_owned(),
        };
        Some(RenameView {
            field: field_view(&edit.text),
            placeholder,
            max_chars: edit.target.max_chars(),
        })
    }

    /// What two presses take away, with its texts at rest, once armed, and
    /// in its tooltip.
    pub(super) fn confirm_view(
        &self,
        target: ArmTarget,
        (label, question, hint): (&str, &str, &str),
    ) -> ConfirmView {
        let now = self.storage.clock.now();
        ConfirmView {
            armed: self.gestures.arming.target(now) == Some(&target),
            target,
            label: label.to_owned(),
            question: question.to_owned(),
            hint: hint.to_owned(),
        }
    }
}

impl NameView {
    /// A name nobody changes from there.
    pub(super) fn plain(text: String) -> Self {
        Self {
            text,
            pencil: None,
            editing: None,
        }
    }
}

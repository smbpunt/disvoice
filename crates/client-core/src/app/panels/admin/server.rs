//! "Server" tab of the admin menu: its password. Its name is changed in place,
//! by its pencil.

use super::super::super::field_text::{FieldText, Revisions};
use super::super::super::intent::Field;

/// State of the tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ServerPanel {
    pub(crate) password: FieldText,
}

impl ServerPanel {
    pub(super) fn new(revisions: &mut Revisions) -> Self {
        Self {
            password: FieldText::written("", revisions),
        }
    }

    /// Edited field of the tab; `None` if it is not one of its fields.
    pub(super) fn field_mut(&mut self, field: Field) -> Option<&mut FieldText> {
        (field == Field::ServerPassword).then_some(&mut self.password)
    }
}

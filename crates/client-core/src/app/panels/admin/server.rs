//! "Server" tab of the admin menu: its name and its password.

use disvoice_protocol::ServerName;

use super::super::super::field_text::{FieldText, Revisions};
use super::super::super::intent::Field;

/// State of the tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ServerPanel {
    pub(crate) name: FieldText,
    pub(crate) password: FieldText,
}

impl ServerPanel {
    pub(super) fn new(name: &ServerName, revisions: &mut Revisions) -> Self {
        Self {
            name: FieldText::written(name.as_str(), revisions),
            password: FieldText::written("", revisions),
        }
    }

    /// Edited field of the tab; `None` if it is not one of its fields.
    pub(super) fn field_mut(&mut self, field: Field) -> Option<&mut FieldText> {
        if field == Field::ServerName {
            Some(&mut self.name)
        } else if field == Field::ServerPassword {
            Some(&mut self.password)
        } else {
            None
        }
    }
}

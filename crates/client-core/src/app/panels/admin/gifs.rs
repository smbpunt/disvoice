//! "GIF" tab of the administration (F588): the search typed.

use super::super::super::field_text::{FieldText, Revisions};

/// State of the tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GifsPanel {
    /// Name searched in the whole library.
    pub(crate) search: FieldText,
}

impl GifsPanel {
    pub(super) fn new(revisions: &mut Revisions) -> Self {
        Self {
            search: FieldText::written("", revisions),
        }
    }
}

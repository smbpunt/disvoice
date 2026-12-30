//! Actions of a message, in English.

use crate::i18n::actions::ActionLabel;

pub(crate) fn label(label: ActionLabel) -> &'static str {
    match label {
        ActionLabel::Copy => "Copy",
        ActionLabel::CopyText => "Copy text",
        ActionLabel::DeleteHint => "Delete this message, for everyone",
        ActionLabel::More => "More",
    }
}

//! Libellés communs, en anglais.

use crate::i18n::common::CommonLabel;

pub(crate) fn label(label: CommonLabel) -> &'static str {
    match label {
        CommonLabel::Cancel => "Cancel",
        CommonLabel::DirectUnavailable => "Direct message unavailable.",
        CommonLabel::Close => "Close",
        CommonLabel::Confirm => "Confirm",
        CommonLabel::Validate => "Save",
        CommonLabel::Create => "Create",
        CommonLabel::Delete => "Delete",
        CommonLabel::Edit => "Edit",
        CommonLabel::Rename => "Rename",
        CommonLabel::Remove => "Remove",
        CommonLabel::Settings => "Settings",
        CommonLabel::MoreOptionsSoon => "More options (coming soon)",
        CommonLabel::ProfileSoon => "Your profile (coming soon)",
        CommonLabel::AppName => "disvoice",
    }
}

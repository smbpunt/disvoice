//! Dates, heures et nombres, en anglais.

use crate::i18n::format::FormatText;

pub(crate) fn text(text: FormatText) -> &'static str {
    match text {
        FormatText::DateTimePattern => "%m/%d/%Y %-I:%M %p",
        FormatText::UnknownDate => "unknown date",
    }
}

pub(crate) fn percent(value: f32) -> String {
    format!("{value:.0}%")
}

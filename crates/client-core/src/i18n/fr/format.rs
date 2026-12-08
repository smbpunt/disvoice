//! Dates, heures et nombres, en français.

use crate::i18n::format::FormatText;

pub(crate) fn text(text: FormatText) -> &'static str {
    match text {
        FormatText::DateTimePattern => "%d/%m/%Y %H:%M",
        FormatText::UnknownDate => "date inconnue",
    }
}

pub(crate) fn percent(value: f32) -> String {
    format!("{value:.0} %")
}

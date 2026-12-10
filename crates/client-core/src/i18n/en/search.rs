//! Recherche, en anglais.

use crate::i18n::search::{SearchLabel, SearchText};

pub(crate) fn label(label: SearchLabel) -> &'static str {
    match label {
        SearchLabel::ThisChannel => "This channel",
        SearchLabel::WholeServer => "Whole server",
        SearchLabel::Title => "Results",
        SearchLabel::Searching => "Searching…",
        SearchLabel::TooShort => "Type at least two characters.",
        SearchLabel::Empty => "No results.",
        SearchLabel::More => "Show more results",
    }
}

pub(crate) fn text(text: &SearchText) -> String {
    match text {
        SearchText::Placeholder(server) => format!("Search in {server}"),
        SearchText::Failed(reason) => format!("Search failed: {reason}"),
    }
}

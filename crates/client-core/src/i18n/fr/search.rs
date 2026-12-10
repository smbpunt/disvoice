//! Recherche, en français.

use crate::i18n::search::{SearchLabel, SearchText};

pub(crate) fn label(label: SearchLabel) -> &'static str {
    match label {
        SearchLabel::ThisChannel => "Ce canal",
        SearchLabel::WholeServer => "Tout le serveur",
        SearchLabel::Title => "Résultats",
        SearchLabel::Searching => "Recherche…",
        SearchLabel::TooShort => "Tapez au moins deux caractères.",
        SearchLabel::Empty => "Aucun résultat.",
        SearchLabel::More => "Voir plus de résultats",
    }
}

pub(crate) fn text(text: &SearchText) -> String {
    match text {
        SearchText::Placeholder(server) => format!("Rechercher dans {server}"),
        SearchText::Failed(reason) => format!("Recherche impossible : {reason}"),
    }
}

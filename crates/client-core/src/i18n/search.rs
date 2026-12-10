//! Recherche (F220 à F224) : barre de l'en-tête du chat, résultats de la
//! colonne de droite et refus.

use super::{Lang, en, fr};

/// Libellé de la recherche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchLabel {
    /// Invite de la barre vide.
    Placeholder,
    /// Portée « Ce canal » (F220).
    ThisChannel,
    /// Portée « Tout le serveur » (F220).
    WholeServer,
    /// Titre de la colonne des résultats.
    Title,
    /// Première page attendue.
    Searching,
    /// Recherche sans mot d'au moins deux caractères (F221).
    TooShort,
    /// Aucun résultat (F222).
    Empty,
    /// Page suivante (F222).
    More,
}

impl SearchLabel {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::search::label(self),
            Lang::En => en::search::label(self),
        }
    }
}

/// Phrase de la recherche, avec ses paramètres.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchText {
    /// Recherche refusée ou interrompue, avec la raison.
    Failed(String),
}

impl SearchText {
    /// Texte dans la langue demandée.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::search::text(self),
            Lang::En => en::search::text(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F221, F222 : les textes de la spécification, mot pour mot, et leur
    /// traduction.
    #[test]
    fn spec_texts_are_kept_word_for_word() {
        let fr = |label: SearchLabel| label.text(Lang::Fr);
        assert_eq!(fr(SearchLabel::ThisChannel), "Ce canal");
        assert_eq!(fr(SearchLabel::WholeServer), "Tout le serveur");
        assert_eq!(fr(SearchLabel::TooShort), "Tapez au moins deux caractères.");
        assert_eq!(fr(SearchLabel::Empty), "Aucun résultat.");
        assert_eq!(fr(SearchLabel::More), "Voir plus de résultats");
        assert_eq!(SearchLabel::Empty.text(Lang::En), "No results.");
        let failed = SearchText::Failed("introuvable".into());
        assert_eq!(failed.text(Lang::Fr), "Recherche impossible : introuvable");
        let failed = SearchText::Failed("not found".into());
        assert_eq!(failed.text(Lang::En), "Search failed: not found");
    }
}

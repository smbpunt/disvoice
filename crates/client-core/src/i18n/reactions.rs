//! Emojis et réactions (F203 à F210) : sélecteur, pastilles, infobulle
//! « qui a réagi » et refus. Le texte de la limite à 5 emojis (F209) est
//! celui du refus `reaction_limit_reached` ([`super::ConnectionText`]).

use crate::app::EmojiCategory;

use super::{Lang, en, fr};

/// Texte des emojis et des réactions, avec ses paramètres.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReactionText {
    /// Action « Réagir » d'un message (F206).
    React,
    /// Action « Retirer » d'une pastille, pour un admin (F210).
    Remove,
    /// Bouton emoji de la zone d'écriture, en infobulle (F203).
    EmojiButton,
    /// Invite de la recherche du sélecteur (F203).
    Search,
    /// Recherche sans résultat.
    NoResult,
    /// Infobulle dont la réponse n'est pas encore arrivée.
    Loading,
    /// « Qui a réagi » n'a pas pu être chargé (F208).
    ReactorsFailed,
    /// Qui a réagi (F208) : les pseudos, puis le nombre de personnes non
    /// nommées.
    Reactors {
        /// Pseudos, 50 au plus.
        names: Vec<String>,
        /// Personnes de plus que les pseudos donnés.
        others: u32,
    },
    /// Onglet d'une catégorie du sélecteur, en infobulle.
    Category(EmojiCategory),
    /// Réaction refusée, avec la raison.
    Failed(String),
}

impl ReactionText {
    /// Texte dans la langue demandée.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::reactions::text(self),
            Lang::En => en::reactions::text(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reactors(others: u32, lang: Lang) -> String {
        let names = vec!["alice".to_owned(), "bob".to_owned()];
        ReactionText::Reactors { names, others }.text(lang)
    }

    /// F208 : singulier et pluriel justes, en français et en anglais.
    #[test]
    fn others_are_counted_with_the_right_plural() {
        assert_eq!(reactors(0, Lang::Fr), "alice, bob");
        assert_eq!(reactors(1, Lang::Fr), "alice, bob et 1 autre");
        assert_eq!(reactors(2, Lang::Fr), "alice, bob et 2 autres");
        assert_eq!(reactors(1, Lang::En), "alice, bob and 1 other");
        assert_eq!(reactors(2, Lang::En), "alice, bob and 2 others");
    }
}

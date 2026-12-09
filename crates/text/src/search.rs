//! Règle de recherche (F221) et texte à indexer.

use std::collections::HashSet;

use crate::fold::{fold, words};

/// Nombre minimal de caractères d'un mot cherché (F221).
const MIN_QUERY_WORD_CHARS: usize = 2;

/// Mots d'une recherche : mots pliés d'au moins deux caractères, sans doublon,
/// dans l'ordre de la recherche (F221).
///
/// La longueur maximale d'une recherche (100 caractères) est vérifiée par le
/// protocole, pas ici.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    words: Vec<String>,
}

impl Query {
    /// Prépare une recherche.
    pub fn new(query: &str) -> Self {
        let folded = fold(query);
        let mut kept: Vec<String> = Vec::new();
        for word in words(&folded) {
            if word.chars().count() >= MIN_QUERY_WORD_CHARS && !kept.iter().any(|w| w == word) {
                kept.push(word.to_owned());
            }
        }
        Self { words: kept }
    }

    /// Mots cherchés, pliés. Chacun ne contient que des lettres et des
    /// chiffres, jamais de majuscule ASCII : le serveur peut les donner tels
    /// quels, en préfixes, à une table FTS5 au tokenizer `ascii` remplie par
    /// [`index_text`].
    pub fn words(&self) -> &[String] {
        &self.words
    }

    /// Vrai si la recherche n'a aucun mot utilisable (« Tapez au moins deux
    /// caractères. »).
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Règle de F221 : vrai si la recherche a au moins un mot et que chacun
    /// est le début d'un mot du message.
    pub fn matches(&self, body: &str) -> bool {
        let folded = fold(body);
        let body_words: Vec<&str> = words(&folded).collect();
        !self.is_empty()
            && self
                .words
                .iter()
                .all(|q| body_words.iter().any(|w| is_hit(q, w)))
    }

    /// Vrai si un mot déjà plié commence par l'un des mots cherchés : c'est
    /// le mot à mettre en évidence dans un extrait.
    pub(crate) fn hits(&self, folded_word: &str) -> bool {
        self.words.iter().any(|q| is_hit(q, folded_word))
    }
}

/// Un mot cherché trouve un mot du message dont il est le début (F221).
fn is_hit(query_word: &str, folded_word: &str) -> bool {
    folded_word.starts_with(query_word)
}

/// Règle de F221, seule référence de la recherche : vrai si `query` a au moins
/// un mot de deux caractères ou plus et que chacun de ses mots est le début
/// d'un mot de `body`, sans tenir compte de la casse ni des accents.
pub fn matches(query: &str, body: &str) -> bool {
    Query::new(query).matches(body)
}

/// Texte à indexer pour un message : ses mots pliés, sans doublon, dans
/// l'ordre, séparés par une espace.
///
/// Le tokenizer `ascii` de FTS5 le redécoupe exactement en ces mots (aucun
/// caractère ASCII autre qu'une lettre minuscule ou un chiffre n'y figure hors
/// des espaces), si bien qu'une requête par préfixes faite des
/// [`Query::words`] trouve les mêmes messages que [`matches`].
pub fn index_text(body: &str) -> String {
    let folded = fold(body);
    let mut seen: HashSet<&str> = HashSet::new();
    let kept: Vec<&str> = words(&folded).filter(|word| seen.insert(word)).collect();
    kept.join(" ")
}

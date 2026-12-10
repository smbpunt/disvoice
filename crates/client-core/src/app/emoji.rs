//! Table des emojis du client (F203 à F205) : catégories du sélecteur et
//! recherche par nom, lues dans la crate `emojis`, celle qui valide le type
//! `Emoji` du protocole (même version, épinglée dans le workspace). Seule
//! la teinte de base est proposée ; les autres teintes, venues d'un autre
//! client, s'affichent dans les pastilles.
//!
//! Les noms sont les noms courts de GitHub (`smile`, `thumbsup`), en
//! français comme en anglais (F205). Un nom correspond à ce qui est tapé
//! s'il commence par lui ou si l'un de ses mots (après un `_`) commence
//! par lui : « heart » trouve `heart`, `heart_eyes` puis `broken_heart`.
//! Les noms qui commencent par le texte tapé passent devant, les plus
//! courts d'abord (le plus proche de ce qui est tapé), puis l'ordre de la
//! table. La même règle sert au sélecteur et à la complétion.

use disvoice_protocol::Emoji;

/// Catégorie du sélecteur : une seule est dessinée à la fois (repli de
/// T56, mémoire de l'atlas des glyphes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmojiCategory {
    /// Visages et émotions.
    Smileys,
    /// Personnes et corps.
    People,
    /// Animaux et nature.
    Animals,
    /// Nourriture et boissons.
    Food,
    /// Voyages et lieux.
    Travel,
    /// Activités.
    Activities,
    /// Objets.
    Objects,
    /// Symboles.
    Symbols,
    /// Drapeaux.
    Flags,
}

impl EmojiCategory {
    /// Toutes les catégories, dans l'ordre de la table.
    pub const ALL: [Self; 9] = [
        Self::Smileys,
        Self::People,
        Self::Animals,
        Self::Food,
        Self::Travel,
        Self::Activities,
        Self::Objects,
        Self::Symbols,
        Self::Flags,
    ];

    fn group(self) -> emojis::Group {
        match self {
            Self::Smileys => emojis::Group::SmileysAndEmotion,
            Self::People => emojis::Group::PeopleAndBody,
            Self::Animals => emojis::Group::AnimalsAndNature,
            Self::Food => emojis::Group::FoodAndDrink,
            Self::Travel => emojis::Group::TravelAndPlaces,
            Self::Activities => emojis::Group::Activities,
            Self::Objects => emojis::Group::Objects,
            Self::Symbols => emojis::Group::Symbols,
            Self::Flags => emojis::Group::Flags,
        }
    }
}

/// Emoji de la table proposé au choix : l'emoji et son nom court.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) emoji: Emoji,
    /// Premier nom court ; vide si la table n'en donne pas.
    pub(crate) name: &'static str,
}

impl Entry {
    /// Infobulle d'une case du sélecteur : `:nom:`, ou le nom long de la
    /// table pour un emoji sans nom court ; rien sans nom du tout.
    pub(crate) fn label(&self) -> Option<String> {
        if !self.name.is_empty() {
            return Some(format!(":{}:", self.name));
        }
        let long = emojis::get(self.emoji.as_str())?.name();
        (!long.is_empty()).then(|| long.to_owned())
    }
}

/// Résultats au plus d'une recherche du sélecteur : la mémoire suit le
/// nombre d'emojis distincts dessinés (T56, environ 70 Ko chacun).
pub(crate) const MAX_FOUND: usize = 80;

/// Emojis d'une catégorie, teinte de base seulement, dans l'ordre de la
/// table.
pub(crate) fn in_category(category: EmojiCategory) -> Vec<Entry> {
    category
        .group()
        .emojis()
        .filter(|emoji| base_tone(emoji))
        .filter_map(entry)
        .collect()
}

/// Premier emoji d'une catégorie : son onglet.
pub(crate) fn symbol(category: EmojiCategory) -> Option<Emoji> {
    category.group().emojis().find_map(entry).map(|e| e.emoji)
}

/// Emojis dont un nom correspond à `typed` (voir le module), `limit` au
/// plus ; rien pour un texte vide.
pub(crate) fn find(typed: &str, limit: usize) -> Vec<Entry> {
    // « thumbs up » cherche comme `thumbs_up`.
    let typed = typed.trim().to_lowercase().replace(' ', "_");
    if typed.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<((u8, usize, &'static str), usize, Emoji)> = emojis::iter()
        .enumerate()
        .filter_map(|(order, emoji)| {
            let found = Emoji::new(emoji.as_str()).ok()?;
            Some((rank(emoji, &typed)?, order, found))
        })
        .collect();
    found.sort_by_key(|((rank, len, _), order, _)| (*rank, *len, *order));
    found
        .into_iter()
        .take(limit)
        .map(|((_, _, name), _, emoji)| Entry { emoji, name })
        .collect()
}

/// Meilleur nom de l'emoji pour ce texte, montré tel quel : rang 0 s'il
/// commence par le texte, 1 si l'un de ses mots commence par lui, puis sa
/// longueur ; `None` : aucun ne correspond.
fn rank(emoji: &'static emojis::Emoji, typed: &str) -> Option<(u8, usize, &'static str)> {
    emoji
        .shortcodes()
        .filter_map(|code| {
            if code.starts_with(typed) {
                Some((0, code.len(), code))
            } else {
                code.match_indices('_')
                    .any(|(at, _)| code[at + 1..].starts_with(typed))
                    .then_some((1, code.len(), code))
            }
        })
        .min()
}

fn base_tone(emoji: &emojis::Emoji) -> bool {
    matches!(emoji.skin_tone(), None | Some(emojis::SkinTone::Default))
}

/// L'emoji de la table, s'il est aussi un `Emoji` du protocole (toujours,
/// la table étant la même).
fn entry(emoji: &'static emojis::Emoji) -> Option<Entry> {
    Some(Entry {
        emoji: Emoji::new(emoji.as_str()).ok()?,
        name: emoji.shortcode().unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn emojis(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|entry| entry.emoji.as_str()).collect()
    }

    /// F205 : les noms courts de GitHub ; le début d'un nom passe devant
    /// le début d'un de ses mots.
    #[test]
    fn names_are_found_by_their_start_then_by_a_word() {
        let found = find("heart", MAX_FOUND);
        assert_eq!(found[0].name, "heart");
        let names: Vec<&str> = found.iter().map(|entry| entry.name).collect();
        let eyes = names.iter().position(|name| *name == "heart_eyes").unwrap();
        let broken = names
            .iter()
            .position(|name| *name == "broken_heart")
            .unwrap();
        assert!(eyes < broken);
        assert_eq!(emojis(&find("THUMBSUP", 8)), ["👍"]);
        assert_eq!(emojis(&find("+1", 8)), ["👍"]);
        // Pas de nom au milieu d'un mot, pas de nom français.
        assert!(find("umbsup", 8).is_empty());
        // Un espace vaut `_`.
        assert_eq!(emojis(&find("broken hea", 8)), ["💔"]);
        assert!(find("sourire", 8).is_empty());
        assert!(find("  ", 8).is_empty());
    }

    /// Mémoire (T56) : la recherche est bornée.
    #[test]
    fn a_search_is_bounded() {
        assert_eq!(find("a", MAX_FOUND).len(), MAX_FOUND);
        assert_eq!(find("a", 3).len(), 3);
    }

    /// F209 : teinte de base seulement ; chaque catégorie a des emojis et
    /// son onglet est son premier.
    #[test]
    fn categories_hold_base_tones_only() {
        let people = in_category(EmojiCategory::People);
        assert!(people.iter().any(|entry| entry.emoji.as_str() == "👍"));
        assert!(!people.iter().any(|entry| entry.emoji.as_str() == "👍🏽"));
        for category in EmojiCategory::ALL {
            let entries = in_category(category);
            assert!(!entries.is_empty(), "{category:?}");
            assert_eq!(symbol(category), Some(entries[0].emoji));
        }
        let smileys = in_category(EmojiCategory::Smileys);
        assert!(smileys.iter().any(|entry| entry.name == "smile"));
    }

    /// Emojis sans nom court : le nom long en infobulle, jamais « :: ».
    #[test]
    fn every_cell_has_a_real_label_or_none() {
        let mut unnamed = 0;
        for category in EmojiCategory::ALL {
            for entry in in_category(category) {
                let label = entry.label();
                assert_ne!(label.as_deref(), Some("::"));
                if entry.name.is_empty() {
                    unnamed += 1;
                    let label = label.expect("nom long");
                    assert!(!label.starts_with(':'), "{label}");
                }
            }
        }
        assert!(unnamed > 0, "la table a des emojis sans nom court");
    }
}

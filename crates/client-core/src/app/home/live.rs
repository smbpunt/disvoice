//! Salons vocaux en direct (F169, F171) : salons occupés, les plus
//! peuplés d'abord, et noms de leurs participants, « Rom, Shadow, Kita et
//! 2 autres ».

/// Avatars montrés au plus sur une carte « En direct » (F171).
pub(crate) const MAX_FACES: usize = 4;

/// Noms montrés quand il y a plus de [`MAX_FACES`] personnes.
const NAMED_WHEN_CROWDED: usize = 3;

/// Salons occupés, les plus peuplés d'abord ; à égalité, l'ordre reçu
/// (ordre de `servers.json`, puis de la liste des salons) est gardé.
pub(crate) fn live_rooms<T>(rooms: Vec<(T, usize)>) -> Vec<(T, usize)> {
    let mut live: Vec<(T, usize)> = rooms.into_iter().filter(|(_, count)| *count > 0).collect();
    live.sort_by(|(_, left), (_, right)| right.cmp(left));
    live
}

/// Salon le plus peuplé (F169), le premier dans l'ordre reçu à égalité.
pub(crate) fn busiest<T>(rooms: Vec<(T, usize)>) -> Option<(T, usize)> {
    live_rooms(rooms).into_iter().next()
}

/// Noms d'un salon : tous jusqu'à quatre, sinon trois et le nombre des
/// autres (toujours deux ou plus).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct People {
    /// Noms écrits, dans l'ordre reçu.
    pub(crate) named: Vec<String>,
    /// Personnes non nommées.
    pub(crate) others: usize,
}

/// Noms à écrire pour ces participants.
pub(crate) fn people(mut names: Vec<String>) -> People {
    if names.len() <= MAX_FACES {
        return People {
            named: names,
            others: 0,
        };
    }
    let others = names.len() - NAMED_WHEN_CROWDED;
    names.truncate(NAMED_WHEN_CROWDED);
    People {
        named: names,
        others,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, WelcomeText};

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    fn line(list: &[&str], lang: Lang) -> String {
        WelcomeText::People(people(names(list))).text(lang)
    }

    /// F171 : les plus peuplés d'abord, l'ordre reçu à égalité, les salons
    /// vides écartés.
    #[test]
    fn live_rooms_are_sorted_by_crowd() {
        let rooms = vec![("a", 2), ("b", 0), ("c", 5), ("d", 2), ("e", 1)];
        assert_eq!(
            live_rooms(rooms.clone()),
            [("c", 5), ("a", 2), ("d", 2), ("e", 1)]
        );
        assert_eq!(busiest(rooms), Some(("c", 5)));
        assert_eq!(busiest(vec![("a", 3), ("b", 3)]), Some(("a", 3)));
        assert_eq!(busiest(vec![("a", 0)]), None);
    }

    /// F171 : « Rom, Shadow, Kita et 2 autres » ; jusqu'à quatre, tous les
    /// noms.
    #[test]
    fn names_end_with_and_n_others() {
        assert_eq!(line(&["Lou"], Lang::Fr), "Lou");
        assert_eq!(line(&["Lou", "Nico"], Lang::Fr), "Lou et Nico");
        assert_eq!(line(&["A", "B", "C", "D"], Lang::Fr), "A, B, C et D");
        assert_eq!(
            line(&["Rom", "Shadow", "Kita", "Ash", "Zed"], Lang::Fr),
            "Rom, Shadow, Kita et 2 autres"
        );
        assert_eq!(line(&["Lou", "Nico"], Lang::En), "Lou and Nico");
        assert_eq!(
            line(&["Rom", "Shadow", "Kita", "Ash", "Zed", "Ivy"], Lang::En),
            "Rom, Shadow, Kita and 3 others"
        );
        assert_eq!(line(&[], Lang::Fr), "");
    }
}

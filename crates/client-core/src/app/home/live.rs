//! Live voice rooms (F169, F171): busy rooms, the most
//! populated first, and names of their participants, "Rom, Shadow, Kita and
//! 2 others".

/// Avatars shown at most on a "Live" card (F171).
pub(crate) const MAX_FACES: usize = 4;

/// Names shown when there are more than [`MAX_FACES`] people.
const NAMED_WHEN_CROWDED: usize = 3;

/// Busy rooms, the most populated first; on a tie, the received order
/// (order of `servers.json`, then of the room list) is kept.
pub(crate) fn live_rooms<T>(rooms: Vec<(T, usize)>) -> Vec<(T, usize)> {
    let mut live: Vec<(T, usize)> = rooms.into_iter().filter(|(_, count)| *count > 0).collect();
    live.sort_by(|(_, left), (_, right)| right.cmp(left));
    live
}

/// Most populated room (F169), the first in the received order on a tie.
pub(crate) fn busiest<T>(rooms: Vec<(T, usize)>) -> Option<(T, usize)> {
    live_rooms(rooms).into_iter().next()
}

/// Names of a room: all up to four, otherwise three and the number of
/// others (always two or more).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct People {
    /// Names written, in received order.
    pub(crate) named: Vec<String>,
    /// People not named.
    pub(crate) others: usize,
}

/// Names to write for these participants.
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

    /// F171: the most populated first, the received order on a tie, empty
    /// rooms dropped.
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

    /// F171: "Rom, Shadow, Kita and 2 others"; up to four, all the
    /// names.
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

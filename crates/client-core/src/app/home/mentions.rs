//! « On parle de vous » (F170) : une entrée par salon qui a des mentions
//! non lues, triées, trois montrées puis « Voir les {n} autres mentions ».

use super::Activity;

/// Entrées montrées avant « Voir les {n} autres mentions ».
pub(crate) const SHOWN_MENTIONS: usize = 3;

/// Salons qui ont des mentions non lues, personnelles ou `@tous`, donnés
/// dans l'ordre de `servers.json` puis de la liste des salons : triés par
/// mentions personnelles, puis `@tous` ; l'ordre reçu à égalité.
pub(crate) fn mention_entries<T>(channels: Vec<(T, Activity)>) -> Vec<(T, Activity)> {
    let mut entries: Vec<(T, Activity)> = channels
        .into_iter()
        .filter(|(_, activity)| activity.mentions() > 0)
        .collect();
    entries.sort_by(|(_, left), (_, right)| {
        (right.personal, right.everyone).cmp(&(left.personal, left.everyone))
    });
    entries
}

/// Entrées montrées et nombre d'entrées cachées : toutes une fois
/// dépliées.
pub(crate) fn shown<T>(mut entries: Vec<T>, expanded: bool) -> (Vec<T>, usize) {
    if expanded || entries.len() <= SHOWN_MENTIONS {
        return (entries, 0);
    }
    let hidden = entries.len() - SHOWN_MENTIONS;
    entries.truncate(SHOWN_MENTIONS);
    (entries, hidden)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn activity(personal: u64, everyone: u64, unread: u64) -> Activity {
        Activity {
            personal,
            everyone,
            unread,
        }
    }

    /// F170 : mentions personnelles, puis `@tous`, puis l'ordre reçu ; les
    /// non-lus sans mention n'ont pas d'entrée et ne départagent pas.
    #[test]
    fn entries_are_sorted_by_personal_then_everyone() {
        let channels = vec![
            ("sans mention", activity(0, 0, 40)),
            ("tous", activity(0, 2, 2)),
            ("perso, premier", activity(1, 0, 1)),
            ("perso et tous", activity(1, 1, 2)),
            ("perso, second", activity(1, 0, 30)),
        ];
        let order: Vec<&str> = mention_entries(channels)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(
            order,
            ["perso et tous", "perso, premier", "perso, second", "tous"]
        );
    }

    /// F170 : trois entrées, puis le nombre des autres ; dépliées, toutes.
    #[test]
    fn three_entries_then_the_rest_on_demand() {
        assert_eq!(shown(vec![1, 2, 3], false), (vec![1, 2, 3], 0));
        assert_eq!(shown(vec![1, 2, 3, 4, 5], false), (vec![1, 2, 3], 2));
        assert_eq!(shown(vec![1, 2, 3, 4, 5], true), (vec![1, 2, 3, 4, 5], 0));
        assert_eq!(shown(Vec::<u8>::new(), false), (Vec::new(), 0));
    }
}

//! "Talking about you" (F170): one entry per room that has unread
//! mentions, sorted, three shown then "See the {n} other mentions".

use super::Activity;

/// Entries shown before "See the {n} other mentions".
pub(crate) const SHOWN_MENTIONS: usize = 3;

/// Rooms that have unread mentions, personal or `@all`, given
/// in the order of `servers.json` then of the room list: sorted by
/// personal mentions, then `@all`; the received order on a tie.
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

/// Entries shown and number of hidden entries: all once
/// unfolded.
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
            direct: 0,
            direct_mentions: 0,
        }
    }

    /// F170: personal mentions, then `@all`, then the received order; unreads
    /// without a mention have no entry and do not break ties.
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

    /// F170: three entries, then the number of the others; unfolded, all.
    #[test]
    fn three_entries_then_the_rest_on_demand() {
        assert_eq!(shown(vec![1, 2, 3], false), (vec![1, 2, 3], 0));
        assert_eq!(shown(vec![1, 2, 3, 4, 5], false), (vec![1, 2, 3], 2));
        assert_eq!(shown(vec![1, 2, 3, 4, 5], true), (vec![1, 2, 3, 4, 5], 0));
        assert_eq!(shown(Vec::<u8>::new(), false), (Vec::new(), 0));
    }
}

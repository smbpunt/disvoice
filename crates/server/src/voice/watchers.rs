//! Who watches each share, as last told to its sharer and to the admins
//! (F460): pure logic. The lists themselves come from `views`.

use std::collections::HashMap;

use disvoice_protocol::UserId;

/// Lists told, by sharer; none: nobody watches.
#[derive(Debug, Default)]
pub(crate) struct ToldWatchers {
    shares: HashMap<UserId, Vec<UserId>>,
}

impl ToldWatchers {
    /// `watchers` watch the share of `sharer`: are they to be told, being
    /// others than the last time?
    pub(crate) fn update(&mut self, sharer: UserId, watchers: &[UserId]) -> bool {
        let told = self.shares.entry(sharer).or_default();
        let changed = told != watchers;
        if changed {
            *told = watchers.to_vec();
        }
        changed
    }

    /// The share of `sharer` stopped, and its viewers with it.
    pub(crate) fn stopped(&mut self, sharer: UserId) {
        self.shares.remove(&sharer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_told_when_it_changes() {
        let [sharer, first, second] = [1, 2, 3].map(|id| UserId::new(id).unwrap());
        let mut told = ToldWatchers::default();
        assert!(!told.update(sharer, &[]), "nobody yet");
        assert!(told.update(sharer, &[first]));
        assert!(!told.update(sharer, &[first]));
        assert!(told.update(sharer, &[second]));
        assert!(!told.update(first, &[]), "another share");
        assert!(told.update(sharer, &[]), "the last one left");
        told.update(sharer, &[first]);
        told.stopped(sharer);
        assert!(!told.update(sharer, &[]), "a new share starts from nobody");
    }
}

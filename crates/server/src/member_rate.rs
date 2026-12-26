//! How many times each member did something over the last minute: the loads of
//! link previews (F420), the launches of videos (F519). Pure and in memory
//! only, the instant given by the caller; lost at a restart, without
//! consequence.

use std::collections::{HashMap, VecDeque};

use disvoice_protocol::{Timestamp, UserId};

/// What is counted together.
const WINDOW_MS: i64 = 60_000;

/// Is `taken` in the minute before `at`? Nothing later counts: the clock was
/// set back, and nobody waits for it to catch up.
fn is_recent(taken: Timestamp, at: Timestamp) -> bool {
    taken.0 > at.0.saturating_sub(WINDOW_MS) && taken <= at
}

/// The last minute of each member, all their sessions together.
#[derive(Debug)]
pub(crate) struct MemberRate {
    per_minute: usize,
    taken: HashMap<UserId, VecDeque<Timestamp>>,
}

impl MemberRate {
    /// Each member has `per_minute` of them in a minute.
    pub(crate) fn new(per_minute: usize) -> Self {
        Self {
            per_minute,
            taken: HashMap::new(),
        }
    }

    /// Has `user` one left at `at`? Nothing is counted.
    pub(crate) fn allows(&self, user: UserId, at: Timestamp) -> bool {
        let recent = self.taken.get(&user).map_or(0, |taken| {
            taken.iter().filter(|t| is_recent(**t, at)).count()
        });
        recent < self.per_minute
    }

    /// Counts one for `user` at `at` if they have one left; `false`
    /// otherwise. The members without any in the last minute are forgotten.
    pub(crate) fn take(&mut self, user: UserId, at: Timestamp) -> bool {
        self.taken.retain(|_, taken| {
            taken.retain(|t| is_recent(*t, at));
            !taken.is_empty()
        });
        let taken = self.taken.entry(user).or_default();
        if taken.len() >= self.per_minute {
            return false;
        }
        taken.push_back(at);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    fn at(seconds: i64) -> Timestamp {
        Timestamp(1_000_000_000 + seconds * 1000)
    }

    /// F420, F519: five a minute, then the sixth waits for the oldest to be a
    /// minute old; another member is not touched.
    #[test]
    fn a_member_has_so_many_a_minute() {
        let mut rate = MemberRate::new(5);
        for second in 0..5 {
            assert!(rate.allows(user(1), at(second)));
            assert!(rate.take(user(1), at(second)));
        }
        assert!(!rate.allows(user(1), at(10)));
        assert!(!rate.take(user(1), at(10)));
        assert!(rate.take(user(2), at(10)), "another member");
        assert!(!rate.take(user(1), at(59)));
        assert!(rate.take(user(1), at(60)), "the first one is a minute old");
        assert!(!rate.take(user(1), at(60)));
    }

    /// The clock set back an hour refuses nobody for an hour.
    #[test]
    fn a_clock_set_back_does_not_hold_anyone() {
        let mut rate = MemberRate::new(1);
        assert!(rate.take(user(1), at(3_600)));
        assert!(rate.allows(user(1), at(0)));
        assert!(rate.take(user(1), at(0)));
        assert!(!rate.take(user(1), at(1)));
    }

    /// The members without a recent one are forgotten.
    #[test]
    fn the_rate_forgets_the_quiet_members() {
        let mut rate = MemberRate::new(5);
        for id in 1..=1000 {
            rate.take(user(id), at(0));
        }
        rate.take(user(1), at(120));
        assert_eq!(rate.taken.len(), 1);
    }
}

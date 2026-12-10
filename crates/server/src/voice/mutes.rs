//! Mics muted by an admin (F108, F109), in pure logic: each order
//! carries the number of its write in the database, and an order older than the
//! last one applied to this user is ignored. Database and relay thus end
//! in the same state, even if two admins act at the same time.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use disvoice_protocol::{ServerMute, UserId};

/// Number of a mute write, increasing in the order of the writes
/// in the database. 0: the state read at startup.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct MuteRevision(u64);

/// Number dispenser, to be called in the database thread right
/// after the write.
#[derive(Debug, Clone, Default)]
pub(crate) struct MuteRevisions(Arc<AtomicU64>);

impl MuteRevisions {
    /// Next number (the first is 1).
    pub(crate) fn next(&self) -> MuteRevision {
        MuteRevision(self.0.fetch_add(1, Ordering::SeqCst) + 1)
    }
}

/// Mutes known to the relay.
#[derive(Debug, Default)]
pub(crate) struct Mutes {
    muted: HashSet<UserId>,
    revisions: HashMap<UserId, MuteRevision>,
}

impl Mutes {
    /// Mutes read from the database at startup.
    pub(crate) fn new(muted: HashSet<UserId>) -> Self {
        Self {
            muted,
            revisions: HashMap::new(),
        }
    }

    /// Applies the numbered order `revision`; `false` if it is older
    /// than the last one applied to this user (nothing changes then).
    pub(crate) fn apply(
        &mut self,
        user: UserId,
        state: ServerMute,
        revision: MuteRevision,
    ) -> bool {
        if self
            .revisions
            .get(&user)
            .is_some_and(|known| *known >= revision)
        {
            return false;
        }
        self.revisions.insert(user, revision);
        match state {
            ServerMute::Muted => self.muted.insert(user),
            ServerMute::Unmuted => self.muted.remove(&user),
        };
        true
    }

    /// Is this user muted?
    pub(crate) fn contains(&self, user: UserId) -> bool {
        self.muted.contains(&user)
    }

    /// Muted users.
    pub(crate) fn set(&self) -> &HashSet<UserId> {
        &self.muted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two admins: mute written as 2, unmute written as 1 but
    /// arrived later; the relay keeps the state of the last write.
    #[test]
    fn an_older_order_arriving_late_is_ignored() {
        let user = UserId::new(1).unwrap();
        let revisions = MuteRevisions::default();
        let (first, second) = (revisions.next(), revisions.next());
        let mut mutes = Mutes::default();
        assert!(mutes.apply(user, ServerMute::Muted, second));
        assert!(!mutes.apply(user, ServerMute::Unmuted, first));
        assert!(mutes.contains(user));
        let third = revisions.next();
        assert!(mutes.apply(user, ServerMute::Unmuted, third));
        assert!(!mutes.contains(user));
        let other = UserId::new(2).unwrap();
        assert!(mutes.apply(other, ServerMute::Muted, first), "per user");
    }
}

//! The only place that publishes the rights: the database thread, right after
//! the job that changed them. Each table goes to everyone who applies it, in
//! the same order, before the job is answered: what follows the answer finds
//! it applied. Published from the task of the request instead, two changes
//! could reach the registry, the voice and the playback in different orders.
//!
//! No deadlock: this thread may wait for room in the queue of a follower, but
//! no follower ever waits for this thread. The registry waits for nobody, the
//! voice for the registry only, and the queue of the playback has no bound.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::UserId;

use super::SqliteStore;
use super::sqlite::RightsTouch;
use crate::files::UploadCuts;
use crate::members::TraceReader;
use crate::rights::{Powers, RightsRevision, RightsTable, Roles, Traces, is_staff, sees_everybody};

/// Someone who applies the rights: the registry, the voice, the playback.
pub(crate) trait RightsFollower: Send {
    /// Hands over a table newer than the previous ones. May block until there
    /// is room, never until the table is applied. A follower that stopped, with
    /// the server, ignores it.
    fn follow(&self, table: Arc<RightsTable>);
}

/// Delay before the rights that could not be read are read again.
const RETRY: Duration = Duration::from_secs(1);

/// Are the rights that everyone applies those of the database?
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Standing {
    /// They are.
    #[default]
    Published,
    /// A change could not be read: to be tried again.
    Late,
}

/// Those who apply the rights, in the order they are told, and the number of
/// the last table.
#[derive(Default)]
pub(super) struct Publisher {
    followers: Vec<Box<dyn RightsFollower>>,
    cuts: Option<UploadCuts>,
    revision: RightsRevision,
    standing: Standing,
    /// The roles of the last table.
    roles: Arc<Roles>,
}

impl Publisher {
    /// From now on `followers`, in this order, get every table, beginning with
    /// that of now, then `cuts` ends the uploads that it no longer allows.
    pub(super) fn start(
        &mut self,
        store: &mut SqliteStore,
        (followers, cuts): (Vec<Box<dyn RightsFollower>>, UploadCuts),
    ) -> Result<(), super::StoreError> {
        self.followers = followers;
        self.cuts = Some(cuts);
        // Nothing written before is told apart.
        store.take_rights_touch();
        self.publish(store)
    }

    /// Publishes the rights if the last job touched them. If they cannot be
    /// read, the failure is that of this job, written all the same: nobody is
    /// told that a change is done while the old rights still apply.
    pub(super) fn after_job(&mut self, store: &mut SqliteStore) -> Result<(), super::StoreError> {
        // Nobody follows before the end of the startup: `start` reads it all.
        if self.followers.is_empty() {
            return Ok(());
        }
        match (store.take_rights_touch(), self.standing) {
            (RightsTouch::Touched, _) => self.publish(store),
            (RightsTouch::Untouched, Standing::Late) => {
                self.retry(store);
                Ok(())
            }
            (RightsTouch::Untouched, Standing::Published) => Ok(()),
        }
    }

    /// How long to wait for a job, which retries too, before `retry`; `None`:
    /// nothing is late.
    pub(super) fn retry_in(&self) -> Option<Duration> {
        match self.standing {
            Standing::Published => None,
            Standing::Late => Some(RETRY),
        }
    }

    /// Publishes the rights that are late.
    pub(super) fn retry(&mut self, store: &mut SqliteStore) {
        // Logged, and late again.
        let _ = self.publish(store);
    }

    fn publish(&mut self, store: &mut SqliteStore) -> Result<(), super::StoreError> {
        let before = Arc::clone(&self.roles);
        let stored = store.catch_up_access().and_then(|()| {
            let stored = store.stored_rights()?;
            let traces = traces_of_moved(store, (&before, &stored.roles))?;
            Ok((stored, traces))
        });
        let (stored, traces) = stored.inspect_err(|error| {
            tracing::error!("rights not published: {error}");
            self.standing = Standing::Late;
        })?;
        self.standing = Standing::Published;
        self.revision = self.revision.next();
        self.roles = Arc::clone(&stored.roles);
        let table = RightsTable::new(self.revision, stored).with_traces(traces);
        let table = Arc::new(table);
        for follower in &self.followers {
            follower.follow(Arc::clone(&table));
        }
        // The uploads last, once nobody can begin another.
        let cut = self.cuts.as_ref();
        cut.map_or(Ok(()), |cuts| cuts.apply(store, &table))
            .inspect_err(|error| {
                tracing::error!("uploads not cut: {error}");
                self.standing = Standing::Late;
            })
    }
}

/// Where the members whose roles are not what they were can be read: those who
/// do not see the members learn it from there, and from nothing else (F602). Not
/// looked for when it tells nobody anything.
fn traces_of_moved(
    store: &SqliteStore,
    (before, after): (&Roles, &Roles),
) -> Result<HashMap<UserId, Traces>, super::StoreError> {
    let everybody_sees =
        |roles: &Roles| roles.everybody().all(|(_, powers)| sees_everybody(powers));
    if everybody_sees(after) {
        return Ok(HashMap::new());
    }
    let staff = |user| {
        after
            .powers_of(user)
            .is_some_and(|powers: Powers| is_staff(powers))
    };
    let moved = after.moved_since(before).into_iter();
    let moved = moved.filter(|user| !staff(*user));
    moved
        .map(|user| Ok((user, store.traces_of(user)?)))
        .collect()
}

#[cfg(test)]
pub(super) mod tests;

//! The only place that publishes the rights: the database thread, right after
//! the job that changed them. Each table goes to everyone who applies it, in
//! the same order, before the job is answered: what follows the answer finds
//! it applied. Published from the task of the request instead, two changes
//! could reach the registry, the voice and the playback in different orders.
//!
//! No deadlock: this thread may wait for room in the queue of a follower, but
//! no follower ever waits for this thread. The registry waits for nobody, the
//! voice for the registry only, and the queue of the playback has no bound.

use std::sync::Arc;
use std::time::Duration;

use super::SqliteStore;
use super::sqlite::RightsTouch;
use crate::files::UploadCuts;
use crate::rights::{RightsRevision, RightsTable};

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
        let stored = store.catch_up_access().and_then(|()| store.stored_rights());
        let stored = stored.inspect_err(|error| {
            tracing::error!("rights not published: {error}");
            self.standing = Standing::Late;
        })?;
        self.standing = Standing::Published;
        self.revision = self.revision.next();
        let table = Arc::new(RightsTable::new(self.revision, stored));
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

#[cfg(test)]
pub(super) mod tests;

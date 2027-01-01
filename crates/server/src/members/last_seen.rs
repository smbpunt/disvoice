//! Last time each member was seen (F586): the only task that writes these
//! dates, in the order the registry saw the members come and leave. It also
//! logs them, so that the logs say no more than the database of an invisible
//! session: nothing. The registry never waits for it.
//!
//! It then tells the admins that the offline members changed, once their
//! dates can be read: `members_changed` follows every `user_disconnected`,
//! whatever made it, and nothing else of what it does.

use std::collections::HashMap;

use disvoice_protocol::{Timestamp, UserId};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::auth::login::UserWriter;
use crate::hub::{HubHandle, MembersNews, OfflineMembers, Passage, Sighting, Sightings};
use crate::provisioning::Atomic;
use crate::storage::{Database, StoreError};

/// Commands of the registry whose sightings are written at once, when the
/// database is late.
const MAX_BATCH: usize = 256;

/// The task that writes the dates.
pub(crate) struct LastSeenTask(JoinHandle<()>);

impl LastSeenTask {
    /// Starts writing what the registry behind `hub` sees.
    pub(crate) fn spawn(
        database: Database,
        hub: HubHandle,
        sightings: mpsc::UnboundedReceiver<Sightings>,
    ) -> Self {
        Self(tokio::spawn(run(database, hub, sightings)))
    }

    /// Waits until everything is written. To be called once the registry is
    /// shut down, before the database is closed.
    pub(crate) async fn finish(self) {
        if let Err(error) = self.0.await {
            tracing::warn!("last seen dates no longer written: {error}");
        }
    }
}

async fn run(
    database: Database,
    hub: HubHandle,
    mut sightings: mpsc::UnboundedReceiver<Sightings>,
) {
    let mut batch = Vec::new();
    let mut due = Due::default();
    while sightings.recv_many(&mut batch, MAX_BATCH).await > 0 {
        batch.iter().flat_map(|s| &s.seen).for_each(log);
        due.add(&batch);
        batch.clear();
        due.settle(&database, &hub).await;
    }
    if !due.dates.is_empty() {
        // Not written so far: last try before the database is closed.
        due.settle(&database, &hub).await;
    }
}

/// Last date of each member, not written yet.
type Dates = HashMap<UserId, Timestamp>;

/// What is still to be done of what the registry saw.
#[derive(Default)]
struct Due {
    dates: Dates,
    /// Are the admins still to be told?
    offline: OfflineMembers,
}

impl Due {
    fn add(&mut self, batch: &[Sightings]) {
        self.dates.extend(dates_of(batch));
        let became = batch.iter().map(|sightings| sightings.offline);
        self.offline = became.fold(self.offline, OfflineMembers::and);
    }

    /// Writes the dates, all at once, then tells the admins; after a failure,
    /// which is logged, all stays due for the next time. The database is
    /// asked even without a date to write: an invisible member who leaves
    /// voice has none, and the announcement would come sooner for them.
    async fn settle(&mut self, database: &Database, hub: &HubHandle) {
        let dates = self.dates.clone();
        let written = database.call(move |store| write(store, &dates)).await;
        if let Err(error) = written.and_then(|written| written) {
            tracing::warn!("last seen dates not written: {error}");
            return;
        }
        self.dates.clear();
        match std::mem::take(&mut self.offline) {
            OfflineMembers::Same => {}
            // Registry gone: nobody is there to be told.
            OfflineMembers::Joined => drop(super::announce(hub, MembersNews::Strangers).await),
            OfflineMembers::StaffJoined => drop(super::announce(hub, MembersNews::Any).await),
        }
    }
}

/// The dates of `batch`, in order: the last one of a member is the right one.
fn dates_of(batch: &[Sightings]) -> impl Iterator<Item = (UserId, Timestamp)> {
    batch
        .iter()
        .flat_map(|sightings| sightings.seen.iter().map(|s| (s.user_id, sightings.at)))
}

/// Writes these dates in one transaction. To be run on the database thread.
fn write<S: UserWriter + Atomic>(store: &mut S, dates: &Dates) -> Result<(), StoreError> {
    store.atomically(|store| {
        for (user_id, at) in dates {
            store.record_last_seen(*user_id, *at)?;
        }
        Ok(())
    })
}

fn log(sighting: &Sighting) {
    let Sighting {
        user_id, nickname, ..
    } = sighting;
    match sighting.passage {
        Passage::Arrival => tracing::info!("{nickname} connected (user {user_id})"),
        Passage::Departure => tracing::info!("{nickname} disconnected (user {user_id})"),
    }
}

#[cfg(test)]
mod tests;

//! Last time each member was seen (F586): the only task that writes these
//! dates, in the order the registry saw the members come and leave. It also
//! logs them, so that the logs say no more than the database of an invisible
//! session: nothing. The registry never waits for it.

use std::collections::HashMap;

use disvoice_protocol::{Timestamp, UserId};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::auth::login::UserWriter;
use crate::hub::{Passage, Sighting, Sightings};
use crate::provisioning::Atomic;
use crate::storage::{Database, StoreError};

/// Commands of the registry whose sightings are written at once, when the
/// database is late.
const MAX_BATCH: usize = 256;

/// The task that writes the dates.
pub(crate) struct LastSeenTask(JoinHandle<()>);

impl LastSeenTask {
    /// Starts writing what the registry sees.
    pub(crate) fn spawn(database: Database, sightings: mpsc::UnboundedReceiver<Sightings>) -> Self {
        Self(tokio::spawn(run(database, sightings)))
    }

    /// Waits until everything is written. To be called once the registry is
    /// shut down, before the database is closed.
    pub(crate) async fn finish(self) {
        if let Err(error) = self.0.await {
            tracing::warn!("last seen dates no longer written: {error}");
        }
    }
}

async fn run(database: Database, mut sightings: mpsc::UnboundedReceiver<Sightings>) {
    let mut batch = Vec::new();
    let mut dates = Dates::new();
    while sightings.recv_many(&mut batch, MAX_BATCH).await > 0 {
        batch.iter().flat_map(|s| &s.seen).for_each(log);
        dates.extend(dates_of(&batch));
        batch.clear();
        note(&database, &mut dates).await;
    }
    if !dates.is_empty() {
        // Not written so far: last try before the database is closed.
        note(&database, &mut dates).await;
    }
}

/// Last date of each member, not written yet.
type Dates = HashMap<UserId, Timestamp>;

/// Writes these dates, all at once. On return, `dates` is empty and they can
/// be read; after a failure, which is logged, they stay for the next time.
async fn note(database: &Database, dates: &mut Dates) {
    let pending = dates.clone();
    let written = database.call(move |store| write(store, &pending)).await;
    match written.and_then(|written| written) {
        Ok(()) => dates.clear(),
        Err(error) => tracing::warn!("last seen dates not written: {error}"),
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

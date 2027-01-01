//! Application of a configuration in memory: message counts,
//! transaction by copy of the state and backup into a text file.

use std::collections::BTreeMap;
use std::path::Path;

use disvoice_protocol::ChannelId;

use super::MemoryStore;
use super::access::Pace;
use crate::provisioning::{Atomic, ConfigStateStore, Snapshot};
use crate::storage::StoreError;

impl ConfigStateStore for MemoryStore {
    fn message_counts(&self) -> Result<Vec<(ChannelId, u64)>, StoreError> {
        let mut counts: BTreeMap<ChannelId, u64> = BTreeMap::new();
        for message in &self.messages {
            *counts.entry(message.channel_id).or_default() += 1;
        }
        Ok(counts.into_iter().collect())
    }
}

impl Atomic for MemoryStore {
    /// The previous state is kept, and put back if `job` fails.
    fn atomically<R, E: From<StoreError>>(
        &mut self,
        job: impl FnOnce(&mut Self) -> Result<R, E>,
    ) -> Result<R, E> {
        let before = self.clone();
        self.pace = Pace::AtTheEnd;
        let result = job(self).and_then(|done| {
            self.pace = before.pace;
            self.follow_rights()?;
            Ok(done)
        });
        if result.is_err() {
            *self = before;
        }
        result
    }
}

impl Snapshot for MemoryStore {
    fn snapshot_into(&self, path: &Path) -> Result<(), StoreError> {
        std::fs::write(path, format!("{self:#?}"))
            .map_err(|error| StoreError::Corrupt(error.to_string()))
    }
}

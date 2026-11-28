//! Application d'une configuration en mémoire : comptes de messages,
//! transaction par copie de l'état et sauvegarde dans un fichier texte.

use std::collections::BTreeMap;
use std::path::Path;

use disvoice_protocol::ChannelId;

use super::MemoryStore;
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
    /// L'état d'avant est gardé, et remis en place si `job` échoue.
    fn atomically<R, E: From<StoreError>>(
        &mut self,
        job: impl FnOnce(&mut Self) -> Result<R, E>,
    ) -> Result<R, E> {
        let before = self.clone();
        let result = job(self);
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

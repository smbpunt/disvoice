//! First start on a mirror file (F52): the empty database is
//! initialized and the file is applied to it in a single transaction.
//! A failure between the two does not leave an initialized but empty database,
//! which the next start would take for the authoritative state (it would
//! then rewrite the admin's file from it).

use super::apply::{self, Atomic, ConfigWriter, Stamp};
use super::{ConfigStateStore, FileApplied, ProvisioningError, plan_changes};
use crate::bootstrap::{BootstrapStore, InitialSettings, SeedOutcome, seed_if_empty};
use crate::config::{Change, NetworkConfig};

/// Initializes the empty database with `settings`, then applies the changes
/// of the file, entirely or not at all. Without backup: a new database
/// has nothing to lose. An already initialized database is refused, without
/// writing anything: it would otherwise pass deletions without backup (F84).
pub(crate) fn seed_and_apply<S>(
    store: &mut S,
    settings: &InitialSettings,
    network: &NetworkConfig,
    changes: &[Change],
    stamp: Stamp,
) -> Result<FileApplied, ProvisioningError>
where
    S: ConfigStateStore + ConfigWriter + Atomic + BootstrapStore,
{
    store.atomically(|store| {
        match seed_if_empty(store, settings)? {
            SeedOutcome::Seeded => {}
            SeedOutcome::AlreadyInitialized => {
                return Err(ProvisioningError::Invalid {
                    line: None,
                    message: "la base est déjà initialisée : premier démarrage impossible"
                        .to_owned(),
                });
            }
        }
        let (plan, target) = plan_changes(store, network, changes, stamp.now)?;
        let effects = apply::apply(store, &plan, &target, stamp)?;
        Ok(FileApplied {
            summary: plan.text(),
            effects,
        })
    })
}

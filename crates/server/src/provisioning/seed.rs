//! Premier démarrage sur un fichier miroir (F52) : la base vide est
//! initialisée et le fichier y est appliqué dans une seule transaction.
//! Un échec entre les deux ne laisse pas une base initialisée mais vide,
//! que le démarrage suivant prendrait pour l'état qui fait foi (il
//! réécrirait alors le fichier de l'admin d'après elle).

use super::apply::{self, Atomic, ConfigWriter, Stamp};
use super::{ConfigStateStore, FileApplied, ProvisioningError, plan_changes};
use crate::bootstrap::{BootstrapStore, InitialSettings, SeedOutcome, seed_if_empty};
use crate::config::{Change, NetworkConfig};

/// Initialise la base vide avec `settings`, puis applique les changements
/// du fichier, en entier ou pas du tout. Sans sauvegarde : une base neuve
/// n'a rien à perdre. Une base déjà initialisée est refusée, sans rien
/// écrire : elle passerait sinon des suppressions sans sauvegarde (F84).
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
        let (plan, target) = plan_changes(store, network, changes)?;
        let effects = apply::apply(store, &plan, &target, stamp)?;
        Ok(FileApplied {
            summary: plan.text(),
            effects,
        })
    })
}

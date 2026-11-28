//! Premier démarrage : réglages d'une base vide et jeton admin (F42). Le
//! contenu de la configuration (canaux, admins, bannissements, limites) y
//! est ensuite appliqué par `provisioning`, comme toute configuration.

use disvoice_protocol::{
    AdminToken, CategoryName, ChannelKind, ChannelName, ServerName, ServerPassword, Timestamp,
};

use crate::auth::password::{self, PasswordDigest};
use crate::random;
use crate::server::StartError;
use crate::storage::{Database, StoreError};

/// Réglages initiaux du serveur.
#[derive(Debug, Clone)]
pub(crate) struct InitialSettings {
    /// Nom du serveur.
    pub(crate) name: ServerName,
    /// Mot de passe haché (`DISVOICE_INITIAL_PASSWORD`, F78) ; `None` pour
    /// un serveur public.
    pub(crate) password: Option<PasswordDigest>,
    /// Jeton admin à usage unique.
    pub(crate) admin_token: AdminToken,
    /// Date de création.
    pub(crate) now: Timestamp,
}

/// Canal à créer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewChannel {
    /// Nom.
    pub(crate) name: ChannelName,
    /// Nature et débit.
    pub(crate) kind: ChannelKind,
}

/// Catégorie à créer, avec ses canaux dans l'ordre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewCategory {
    /// Nom.
    pub(crate) name: CategoryName,
    /// Canaux de la catégorie.
    pub(crate) channels: Vec<NewChannel>,
}

/// Disposition initiale : canaux hors catégorie puis catégories, dans
/// l'ordre. Vide au démarrage (la configuration crée les canaux) ; les
/// tests du stockage s'en servent pour peupler une base.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct InitialLayout {
    /// Canaux hors catégorie.
    pub(crate) channels: Vec<NewChannel>,
    /// Catégories.
    pub(crate) categories: Vec<NewCategory>,
}

/// Stockage initialisable une seule fois.
pub(crate) trait BootstrapStore {
    /// La base a-t-elle déjà été initialisée ?
    fn is_initialized(&self) -> Result<bool, StoreError>;
    /// Écrit réglages et disposition, d'un seul tenant.
    fn initialize(
        &mut self,
        settings: &InitialSettings,
        layout: &InitialLayout,
    ) -> Result<(), StoreError>;
}

/// Ce qu'a fait l'amorçage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SeedOutcome {
    /// Base vide : elle a été initialisée.
    Seeded,
    /// Base déjà initialisée : rien n'a été modifié.
    AlreadyInitialized,
}

/// Initialise une base vide : nom, mot de passe initial haché et jeton
/// admin. Le mot de passe n'est donc lu que sur une base vide (F78).
pub(crate) async fn seed(
    database: &Database,
    name: ServerName,
    password: Option<ServerPassword>,
    now: Timestamp,
) -> Result<(), StartError> {
    let settings = initial_settings(name, password, now).await?;
    let outcome = database
        .call(move |store| seed_if_empty(store, &settings))
        .await??;
    if outcome == SeedOutcome::Seeded {
        tracing::info!("premier démarrage : base créée depuis la configuration");
    }
    Ok(())
}

/// Réglages d'une base neuve : mot de passe haché (calcul bloquant, hors
/// des tâches Tokio) et jeton admin tiré au hasard.
pub(crate) async fn initial_settings(
    name: ServerName,
    password: Option<ServerPassword>,
    now: Timestamp,
) -> Result<InitialSettings, StartError> {
    tokio::task::spawn_blocking(move || -> Result<InitialSettings, StartError> {
        Ok(InitialSettings {
            name,
            password: password.as_ref().map(password::hash).transpose()?,
            admin_token: random::admin_token()?,
            now,
        })
    })
    .await?
}

/// Initialise la base si elle est vide.
pub(crate) fn seed_if_empty<S: BootstrapStore>(
    store: &mut S,
    settings: &InitialSettings,
) -> Result<SeedOutcome, StoreError> {
    if store.is_initialized()? {
        return Ok(SeedOutcome::AlreadyInitialized);
    }
    store.initialize(settings, &InitialLayout::default())?;
    Ok(SeedOutcome::Seeded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server_info::SettingsStore;
    use crate::storage::memory::MemoryStore;

    fn settings(name: &str) -> InitialSettings {
        InitialSettings {
            name: ServerName::new(name).unwrap(),
            password: None,
            admin_token: AdminToken::from_bytes([1; 16]),
            now: Timestamp(0),
        }
    }

    #[test]
    fn seeds_only_an_empty_store() {
        let mut store = MemoryStore::default();
        let first = seed_if_empty(&mut store, &settings("A")).unwrap();
        assert_eq!(first, SeedOutcome::Seeded);
        let second = seed_if_empty(&mut store, &settings("B")).unwrap();
        assert_eq!(second, SeedOutcome::AlreadyInitialized);
        assert_eq!(store.server_settings().unwrap().name.as_str(), "A");
    }
}

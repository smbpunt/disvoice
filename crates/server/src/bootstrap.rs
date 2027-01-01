//! First start: settings of an empty database and admin token (F42). The
//! content of the configuration (channels, admins, bans, limits) is
//! then applied by `provisioning`, like any configuration.

use disvoice_protocol::{
    AdminToken, CategoryName, ChannelName, ChannelType, ServerName, ServerPassword, Timestamp,
};

use crate::auth::password::{self, PasswordDigest};
use crate::random;
use crate::server::StartError;
use crate::storage::{Database, StoreError};

/// Initial server settings.
#[derive(Debug, Clone)]
pub(crate) struct InitialSettings {
    /// Server name.
    pub(crate) name: ServerName,
    /// Hashed password (`DISVOICE_INITIAL_PASSWORD`, F78); `None` for
    /// a public server.
    pub(crate) password: Option<PasswordDigest>,
    /// One-time admin token.
    pub(crate) admin_token: AdminToken,
    /// Creation date.
    pub(crate) now: Timestamp,
}

/// Channel to create.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewChannel {
    /// Name.
    pub(crate) name: ChannelName,
    /// Voice or text.
    pub(crate) channel_type: ChannelType,
}

/// Category to create, with its channels in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewCategory {
    /// Name.
    pub(crate) name: CategoryName,
    /// Channels of the category.
    pub(crate) channels: Vec<NewChannel>,
}

/// Initial layout: channels outside any category then categories, in
/// order. Empty at startup (the configuration creates the channels); the
/// storage tests use it to populate a database.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct InitialLayout {
    /// Channels outside any category.
    pub(crate) channels: Vec<NewChannel>,
    /// Categories.
    pub(crate) categories: Vec<NewCategory>,
}

/// Storage that can be initialized only once.
pub(crate) trait BootstrapStore {
    /// Has the database already been initialized?
    fn is_initialized(&self) -> Result<bool, StoreError>;
    /// Writes settings and layout, in one go.
    fn initialize(
        &mut self,
        settings: &InitialSettings,
        layout: &InitialLayout,
    ) -> Result<(), StoreError>;
}

/// What the bootstrap did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SeedOutcome {
    /// Empty database: it was initialized.
    Seeded,
    /// Database already initialized: nothing was modified.
    AlreadyInitialized,
}

/// Initializes an empty database: name, hashed initial password and admin
/// token. The password is thus read only on an empty database (F78).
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
        tracing::info!("first start: database created from the configuration");
    }
    Ok(())
}

/// Settings of a new database: hashed password (blocking computation, outside
/// Tokio tasks) and randomly drawn admin token.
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

/// Initializes the database if it is empty.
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

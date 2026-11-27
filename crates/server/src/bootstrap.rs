//! Premier démarrage : réglages et canaux du fichier recopiés dans une base
//! vide (F52), jeton admin créé (F42). Ensuite, la base fait foi.

use disvoice_protocol::{
    AdminToken, CategoryName, ChannelKind, ChannelName, ServerName, Timestamp,
};

use crate::auth::password::PasswordDigest;
use crate::config::Config;
use crate::storage::StoreError;

/// Réglages initiaux du serveur.
#[derive(Debug, Clone)]
pub(crate) struct InitialSettings {
    /// Nom du serveur.
    pub(crate) name: ServerName,
    /// Mot de passe haché ; `None` pour un serveur public.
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

/// Disposition initiale : canaux hors catégorie puis catégories, dans l'ordre.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct InitialLayout {
    /// Canaux hors catégorie.
    pub(crate) channels: Vec<NewChannel>,
    /// Catégories.
    pub(crate) categories: Vec<NewCategory>,
}

impl InitialLayout {
    /// Disposition décrite par le fichier de configuration.
    pub(crate) fn from_config(config: &Config) -> Self {
        let channel = |channel: &crate::config::InitialChannel| NewChannel {
            name: channel.name.clone(),
            kind: channel.kind(config.default_bitrate),
        };
        Self {
            channels: config.channels.iter().map(channel).collect(),
            categories: config
                .categories
                .iter()
                .map(|category| NewCategory {
                    name: category.name.clone(),
                    channels: category.channels.iter().map(channel).collect(),
                })
                .collect(),
        }
    }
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
    /// Base vide : le contenu du fichier y a été recopié.
    Seeded,
    /// Base déjà initialisée : rien n'a été modifié.
    AlreadyInitialized,
}

/// Recopie réglages et canaux dans la base si elle est vide (F52).
pub(crate) fn seed_if_empty<S: BootstrapStore>(
    store: &mut S,
    settings: &InitialSettings,
    layout: &InitialLayout,
) -> Result<SeedOutcome, StoreError> {
    if store.is_initialized()? {
        return Ok(SeedOutcome::AlreadyInitialized);
    }
    store.initialize(settings, layout)?;
    Ok(SeedOutcome::Seeded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DEFAULT_CONFIG;
    use crate::server_info::LayoutStore;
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
    fn layout_follows_config_order() {
        let config = Config::from_toml(DEFAULT_CONFIG).unwrap();
        let layout = InitialLayout::from_config(&config);
        assert_eq!(layout.channels[0].name.as_str(), "accueil");
        assert_eq!(layout.categories[0].name.as_str(), "Général");
        assert_eq!(layout.categories[0].channels.len(), 2);
        assert_eq!(layout.categories[1].name.as_str(), "Jeux");
    }

    #[test]
    fn seeds_only_an_empty_store() {
        let config = Config::from_toml(DEFAULT_CONFIG).unwrap();
        let layout = InitialLayout::from_config(&config);
        let mut store = MemoryStore::default();
        let first = seed_if_empty(&mut store, &settings("A"), &layout).unwrap();
        assert_eq!(first, SeedOutcome::Seeded);
        let seeded = store.layout().unwrap();
        let second = seed_if_empty(&mut store, &settings("B"), &InitialLayout::default()).unwrap();
        assert_eq!(second, SeedOutcome::AlreadyInitialized);
        assert_eq!(store.layout().unwrap(), seeded);
    }
}

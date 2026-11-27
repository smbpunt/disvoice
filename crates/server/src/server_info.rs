//! Réglages et disposition du serveur tels qu'envoyés aux clients.

use disvoice_protocol::{
    Bitrate, CategoryInfo, ChannelInfo, OnlineUser, ServerName, ServerSnapshot,
};

use crate::auth::password::{self, PasswordDigest};
use crate::storage::StoreError;

/// Réglages modifiables du serveur, tels qu'en base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ServerSettings {
    /// Nom du serveur.
    pub(crate) name: ServerName,
    /// Mot de passe haché ; `None` pour un serveur public.
    pub(crate) password: Option<PasswordDigest>,
}

/// Catégories et canaux, triés pour l'affichage.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Layout {
    /// Catégories par position.
    pub(crate) categories: Vec<CategoryInfo>,
    /// Canaux par catégorie (hors catégorie d'abord) puis position.
    pub(crate) channels: Vec<ChannelInfo>,
}

/// Lecture des réglages du serveur.
pub(crate) trait SettingsStore {
    /// Réglages courants.
    fn server_settings(&self) -> Result<ServerSettings, StoreError>;
}

/// Lecture de la disposition des canaux.
pub(crate) trait LayoutStore {
    /// Disposition courante.
    fn layout(&self) -> Result<Layout, StoreError>;
}

/// État envoyé dans `welcome`.
pub(crate) fn snapshot(
    settings: &ServerSettings,
    layout: Layout,
    users: Vec<OnlineUser>,
    default_bitrate: Bitrate,
) -> ServerSnapshot {
    ServerSnapshot {
        name: settings.name.clone(),
        access: password::access(settings.password.as_ref()),
        default_bitrate,
        categories: layout.categories,
        channels: layout.channels,
        users,
        // La présence vocale (T2b) s'ajoutera ici ; les non-lus sont
        // complétés par `chat::unread_for` à l'ouverture de session.
        voice_states: Vec::new(),
        unread: Vec::new(),
    }
}

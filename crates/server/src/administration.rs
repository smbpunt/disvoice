//! Réglages du serveur modifiés par les admins : nom et mot de passe.
//! Les sessions ouvertes restent connectées ; les nouvelles voient le
//! nouveau nom dans `hello` et doivent fournir le nouveau mot de passe.

use disvoice_protocol::{
    Bitrate, ErrorCode, ServerMessage, ServerName, ServerPassword, VideoBitrate,
};

use crate::auth::password::{self, PasswordDigest};
use crate::config::MaxUsers;
use crate::hub::Scope;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Action, authorize};
use crate::storage::StoreError;

/// Écriture des réglages du serveur.
pub(crate) trait SettingsWriter {
    /// Enregistre le nom du serveur.
    fn set_server_name(&mut self, name: &ServerName) -> Result<(), StoreError>;
    /// Enregistre le mot de passe haché ; `None` rend le serveur public.
    fn set_server_password(&mut self, digest: Option<&PasswordDigest>) -> Result<(), StoreError>;
}

/// Écriture des réglages modifiables à chaud : ils sont relus en base à
/// chaque connexion (maximum d'utilisateurs) et à chaque création de canal
/// vocal (débit par défaut).
pub(crate) trait LimitsWriter {
    /// Enregistre le nombre maximum d'utilisateurs connectés.
    fn set_max_users(&mut self, max_users: MaxUsers) -> Result<(), StoreError>;
    /// Enregistre le débit des nouveaux canaux vocaux.
    fn set_default_bitrate(&mut self, bitrate: Bitrate) -> Result<(), StoreError>;
    /// Enregistre le plafond de débit d'un partage d'écran (F125).
    fn set_share_max_bitrate(&mut self, bitrate: VideoBitrate) -> Result<(), StoreError>;
}

/// `set_server_name` : enregistre puis diffuse `server_renamed`.
pub(crate) async fn set_server_name(
    context: &Context,
    caller: Caller,
    name: ServerName,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::ManageServer)?;
    let stored = name.clone();
    context
        .database
        .call(move |db| db.set_server_name(&stored))
        .await
        .map_err(internal)?
        .map_err(internal)?;
    let message = ServerMessage::ServerRenamed { name };
    context
        .hub
        .broadcast(Scope::Everyone, message)
        .await
        .map_err(internal)
}

/// `set_server_password` : hache (Argon2, hors des tâches Tokio), enregistre
/// puis diffuse `server_access_changed`.
pub(crate) async fn set_server_password(
    context: &Context,
    caller: Caller,
    password: Option<ServerPassword>,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::ManageServer)?;
    let digest = match password {
        Some(password) => Some(
            tokio::task::spawn_blocking(move || password::hash(&password))
                .await
                .map_err(internal)?
                .map_err(internal)?,
        ),
        None => None,
    };
    let access = password::access(digest.as_ref());
    context
        .database
        .call(move |db| db.set_server_password(digest.as_ref()))
        .await
        .map_err(internal)?
        .map_err(internal)?;
    let message = ServerMessage::ServerAccessChanged { access };
    context
        .hub
        .broadcast(Scope::Everyone, message)
        .await
        .map_err(internal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bootstrap::{BootstrapStore, InitialLayout, InitialSettings};
    use crate::server_info::SettingsStore;
    use crate::storage::SqliteStore;
    use crate::storage::memory::MemoryStore;
    use disvoice_protocol::{AdminToken, Timestamp};

    fn scenario<S: SettingsWriter + LimitsWriter + SettingsStore + BootstrapStore>(mut store: S) {
        let initial = InitialSettings {
            name: ServerName::new("Avant").unwrap(),
            password: None,
            admin_token: AdminToken::from_bytes([1; 16]),
            now: Timestamp(0),
        };
        store
            .initialize(&initial, &InitialLayout::default())
            .unwrap();
        let name = ServerName::new("Après").unwrap();
        store.set_server_name(&name).unwrap();
        let digest = password::hash(&ServerPassword::new("secret").unwrap()).unwrap();
        store.set_server_password(Some(&digest)).unwrap();
        let settings = store.server_settings().unwrap();
        assert_eq!(settings.name, name);
        assert_eq!(settings.password, Some(digest));
        store.set_server_password(None).unwrap();
        assert_eq!(store.server_settings().unwrap().password, None);
        let (max_users, bitrate) = (MaxUsers::new(3).unwrap(), Bitrate::from_kbps(96).unwrap());
        store.set_max_users(max_users).unwrap();
        store.set_default_bitrate(bitrate).unwrap();
        let video = VideoBitrate::from_kbps(6000).unwrap();
        assert_eq!(
            store.server_settings().unwrap().share_max_bitrate,
            VideoBitrate::DEFAULT
        );
        store.set_share_max_bitrate(video).unwrap();
        let settings = store.server_settings().unwrap();
        assert_eq!(settings.max_users, max_users);
        assert_eq!(settings.default_bitrate, bitrate);
        assert_eq!(settings.share_max_bitrate, video);
    }

    #[test]
    fn settings_are_written_in_memory() {
        scenario(MemoryStore::default());
    }

    #[test]
    fn settings_are_written_in_sqlite() {
        scenario(SqliteStore::open_in_memory().unwrap());
    }
}

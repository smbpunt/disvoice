//! Réglages du serveur modifiés par les admins : nom et mot de passe.
//! Les sessions ouvertes restent connectées ; les nouvelles voient le
//! nouveau nom dans `hello` et doivent fournir le nouveau mot de passe.

use disvoice_protocol::{ErrorCode, ServerMessage, ServerName, ServerPassword};

use crate::auth::password::{self, PasswordDigest};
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

    fn scenario<S: SettingsWriter + SettingsStore + BootstrapStore>(mut store: S) {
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

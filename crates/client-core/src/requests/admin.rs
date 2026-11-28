//! Requêtes de modération et d'administration (F40, F41, F90), réservées
//! aux admins.

use disvoice_protocol::{
    BanDuration, ClientMessage, PublicKey, Role, ServerName, ServerPassword, UserId,
};

use crate::connection::{Connection, ConnectionError};

impl Connection {
    /// Expulse un utilisateur connecté ; il peut revenir.
    pub async fn kick(&mut self, user_id: UserId) -> Result<(), ConnectionError> {
        self.request(ClientMessage::Kick { user_id }).await
    }

    /// Bannit une identité, définitivement ou pour une durée (F41).
    pub async fn ban(
        &mut self,
        user_id: UserId,
        duration: BanDuration,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::Ban { user_id, duration }).await
    }

    /// Lève le bannissement d'une identité (F90) ; `not_found` si elle n'est
    /// pas bannie.
    pub async fn unban(&mut self, public_key: PublicKey) -> Result<(), ConnectionError> {
        self.request(ClientMessage::Unban { public_key }).await
    }

    /// Promeut ou rétrograde un utilisateur.
    pub async fn set_role(&mut self, user_id: UserId, role: Role) -> Result<(), ConnectionError> {
        self.request(ClientMessage::SetRole { user_id, role }).await
    }

    /// Renomme le serveur.
    pub async fn set_server_name(&mut self, name: ServerName) -> Result<(), ConnectionError> {
        self.request(ClientMessage::SetServerName { name }).await
    }

    /// Change le mot de passe du serveur ; `None` le rend public.
    pub async fn set_server_password(
        &mut self,
        password: Option<ServerPassword>,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::SetServerPassword { password })
            .await
    }
}

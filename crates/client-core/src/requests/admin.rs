//! Requêtes de modération et d'administration (F40, F41, F90), et de
//! modération vocale (F108, F110, F111), réservées aux admins.

use disvoice_protocol::{
    BanDuration, ChannelId, ClientMessage, PublicKey, Role, ServerMute, ServerName, ServerPassword,
    UserId,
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

    /// Coupe ou rétablit le micro d'un utilisateur, connecté ou non (F108).
    pub async fn server_mute(
        &mut self,
        user_id: UserId,
        state: ServerMute,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::ServerMute { user_id, state })
            .await
    }

    /// Déplace un utilisateur en vocal vers un autre canal vocal (F110).
    pub async fn move_voice(
        &mut self,
        user_id: UserId,
        channel_id: ChannelId,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::MoveVoice {
            user_id,
            channel_id,
        })
        .await
    }

    /// Sort un utilisateur du vocal ; il reste connecté (F111).
    pub async fn remove_from_voice(&mut self, user_id: UserId) -> Result<(), ConnectionError> {
        self.request(ClientMessage::RemoveFromVoice { user_id })
            .await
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

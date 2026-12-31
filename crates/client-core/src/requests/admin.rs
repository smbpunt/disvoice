//! Moderation and administration requests (F40, F41, F90), and voice
//! moderation (F108, F110, F111), reserved for admins.

use disvoice_protocol::{
    BanDuration, ChannelId, ClientMessage, ErrorCode, PublicKey, ServerMute, ServerName,
    ServerPassword, UserId,
};

use crate::state::Role;

use crate::connection::{Connection, ConnectionError};

impl Connection {
    /// Kicks a connected user; they can come back.
    pub async fn kick(&mut self, user_id: UserId) -> Result<(), ConnectionError> {
        self.request(ClientMessage::Kick { user_id }).await
    }

    /// Bans an identity, permanently or for a duration (F41).
    pub async fn ban(
        &mut self,
        user_id: UserId,
        duration: BanDuration,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::Ban { user_id, duration }).await
    }

    /// Lifts the ban on an identity (F90); `not_found` if it is not
    /// banned.
    pub async fn unban(&mut self, public_key: PublicKey) -> Result<(), ConnectionError> {
        self.request(ClientMessage::Unban { public_key }).await
    }

    /// Makes a user an admin, or no longer one: gives them the admin role, or
    /// takes it back.
    pub async fn set_role(&mut self, user_id: UserId, role: Role) -> Result<(), ConnectionError> {
        let request = role.request(user_id, &self.welcome().server.roles);
        let request = request.ok_or(ConnectionError::Rejected(ErrorCode::NotFound))?;
        self.request(ClientMessage::Roles(request)).await
    }

    /// Mutes or unmutes a user's microphone, connected or not (F108).
    pub async fn server_mute(
        &mut self,
        user_id: UserId,
        state: ServerMute,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::ServerMute { user_id, state })
            .await
    }

    /// Moves a voice user to another voice channel (F110).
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

    /// Removes a user from voice; they stay connected (F111).
    pub async fn remove_from_voice(&mut self, user_id: UserId) -> Result<(), ConnectionError> {
        self.request(ClientMessage::RemoveFromVoice { user_id })
            .await
    }

    /// Renames the server.
    pub async fn set_server_name(&mut self, name: ServerName) -> Result<(), ConnectionError> {
        self.request(ClientMessage::SetServerName { name }).await
    }

    /// Changes the server password; `None` makes it public.
    pub async fn set_server_password(
        &mut self,
        password: Option<ServerPassword>,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::SetServerPassword { password })
            .await
    }
}

//! What the tools need from the server, as small traits: the real
//! connection ([`ManagerLink`](super::ManagerLink)) and the test fake
//! implement them. Rights are checked by the server, never here.

use std::future::Future;

use disvoice_protocol::{
    BanDuration, ChannelId, ChannelName, CleanupAction, CleanupCount, CleanupTarget,
    ConfigRevision, ConfigText, DeletionPolicy, ErrorCode, OnlineUser, Profile, ProfileFeatures,
    PublicKey, StorageReport, UserId,
};

use crate::requests::{ConfigOutcome, ServerConfig};
use crate::servers::ConnectionStatus;

/// Failure of a tool request.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LinkError {
    /// The server refused the request (rights, deletions, revision...).
    #[error("refused by the server: {0:?}")]
    Rejected(ErrorCode),
    /// Not connected to the server: connection state.
    #[error("not connected to the server: {0:?}")]
    Unavailable(ConnectionStatus),
    /// The connection was cut before the response.
    #[error("connection cut before the response")]
    Interrupted,
    /// The server accepted the request without sending the expected response.
    #[error("server response not received")]
    NoResponse,
}

/// Connected users, as seen by this session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Presence {
    /// This session.
    pub me: UserId,
    /// Connected users, by identifier.
    pub users: Vec<OnlineUser>,
    /// Parts of the profile the server enables (F312).
    pub features: ProfileFeatures,
}

/// Server configuration as TOML (F87 to F89).
pub trait ConfigLink {
    /// Current configuration and its revision.
    fn get_config(&mut self) -> impl Future<Output = Result<ServerConfig, LinkError>> + Send;

    /// What applying `toml` would change, without modifying anything.
    fn plan_config(
        &mut self,
        toml: ConfigText,
        base_revision: ConfigRevision,
    ) -> impl Future<Output = Result<ConfigOutcome, LinkError>> + Send;

    /// Applies `toml`, entirely or not at all.
    fn apply_config(
        &mut self,
        toml: ConfigText,
        base_revision: ConfigRevision,
        deletions: DeletionPolicy,
    ) -> impl Future<Output = Result<ConfigOutcome, LinkError>> + Send;
}

/// Moderation (F90).
pub trait ModerationLink {
    /// Kicks a connected user.
    fn kick(&mut self, user_id: UserId) -> impl Future<Output = Result<(), LinkError>> + Send;

    /// Bans a user.
    fn ban(
        &mut self,
        user_id: UserId,
        duration: BanDuration,
    ) -> impl Future<Output = Result<(), LinkError>> + Send;

    /// Lifts the ban on an identity.
    fn unban(
        &mut self,
        public_key: PublicKey,
    ) -> impl Future<Output = Result<(), LinkError>> + Send;
}

/// Who is connected, and who this session is.
pub trait PresenceLink {
    /// Public key of this session's identity: enough to explain
    /// how to declare it admin.
    fn public_key(&self) -> PublicKey;

    /// Connected users.
    fn presence(&mut self) -> impl Future<Output = Result<Presence, LinkError>> + Send;
}

/// Profiles, read only (F313): no tool writes in a profile.
pub trait MemberLink {
    /// Profile of a member (`fetch_profile`), as the server shows it to
    /// this session.
    fn profile(
        &mut self,
        user_id: UserId,
    ) -> impl Future<Output = Result<Profile, LinkError>> + Send;
}

/// Storage and cleanups (F255, F256, F262).
pub trait StorageLink {
    /// View of the storage.
    fn fetch_storage(&mut self) -> impl Future<Output = Result<StorageReport, LinkError>> + Send;

    /// What `target` would remove, without removing anything.
    fn plan_cleanup(
        &mut self,
        target: CleanupTarget,
    ) -> impl Future<Output = Result<CleanupCount, LinkError>> + Send;

    /// Performs the cleanup; returns what really left.
    fn apply_cleanup(
        &mut self,
        target: CleanupAction,
        deletions: DeletionPolicy,
    ) -> impl Future<Output = Result<CleanupCount, LinkError>> + Send;

    /// Name of a channel known to this session, to label the storage
    /// figures; `None` if this session does not see it.
    fn channel_name(&self, channel_id: ChannelId) -> Option<ChannelName>;
}

/// Everything the administration tools need.
pub trait AdminLink: ConfigLink + ModerationLink + PresenceLink + MemberLink + StorageLink {}

impl<T: ConfigLink + ModerationLink + PresenceLink + MemberLink + StorageLink> AdminLink for T {}

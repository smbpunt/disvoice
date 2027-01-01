//! Fake link for tests: remembers the requests sent and returns
//! prepared responses, or the same refusal to all.

use crate::state::Role;
use disvoice_protocol::{
    BanDuration, ChannelId, ChannelName, CleanupAction, CleanupCount, CleanupTarget, ConfigChange,
    ConfigRevision, ConfigText, DeletionPolicy, ErrorCode, MemberCount, Nickname, OnlineUser,
    Profile, ProfileFeatures, ProfileLinks, PublicKey, StorageReport, Timestamp, UserId,
};

use super::link::{
    ConfigLink, LinkError, MemberLink, ModerationLink, Presence, PresenceLink, StorageLink,
};
use crate::requests::{ConfigOutcome, ServerConfig};

/// Request received by the fake link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Sent {
    GetConfig,
    Plan(ConfigText, ConfigRevision),
    Apply(ConfigText, ConfigRevision, DeletionPolicy),
    Presence,
    FetchProfile(UserId),
    Kick(UserId),
    Ban(UserId, BanDuration),
    Unban(PublicKey),
    FetchStorage,
    PlanCleanup(CleanupTarget),
    ApplyCleanup(CleanupAction, DeletionPolicy),
}

pub(super) struct FakeLink {
    pub(super) sent: Vec<Sent>,
    /// Refusal returned to any request, if there is one.
    pub(super) refusal: Option<LinkError>,
    /// Changes returned by the plan and the apply.
    pub(super) changes: Vec<ConfigChange>,
    pub(super) config: ServerConfig,
    pub(super) presence: Presence,
    /// Returned by `profile`; an absent member is `not_found`.
    pub(super) profiles: Vec<Profile>,
    /// Returned by `fetch_storage`.
    pub(super) storage: StorageReport,
    /// Returned by the plan and the application of a cleanup.
    pub(super) cleanup: CleanupCount,
    /// Channels this session sees, by identifier.
    pub(super) channels: Vec<(ChannelId, ChannelName)>,
}

pub(super) fn user(id: u64, nickname: &str, role: Role) -> OnlineUser {
    OnlineUser {
        user_id: UserId::new(id).unwrap(),
        nickname: Nickname::new(nickname).unwrap(),
        standing: crate::state::role::fixtures::standing(role),
        status: disvoice_protocol::Status::Online,
        avatar: None,
    }
}

/// Profile of an online user: no tagline, link nor picture.
pub(super) fn profile(user: &OnlineUser) -> Profile {
    Profile {
        user_id: user.user_id,
        nickname: user.nickname.clone(),
        standing: user.standing.clone(),
        status: Some(user.status),
        tagline: None,
        links: ProfileLinks::default(),
        avatar: None,
        member_since: Timestamp(1_795_804_200_000),
        message_count: MemberCount::new(0).unwrap(),
        direct: disvoice_protocol::DirectAvailability::Available,
    }
}

pub(super) fn key() -> PublicKey {
    PublicKey::from_hex(&"ab".repeat(32)).unwrap()
}

impl FakeLink {
    pub(super) fn new() -> Self {
        let users = vec![user(1, "alice", Role::Admin), user(2, "mcp", Role::Admin)];
        Self {
            sent: Vec::new(),
            refusal: None,
            changes: Vec::new(),
            config: ServerConfig {
                toml: ConfigText::new("config_version = 3\nname = \"Test\"\n").unwrap(),
                revision: ConfigRevision::from_bytes([7; 32]),
            },
            profiles: users.iter().map(profile).collect(),
            presence: Presence {
                me: UserId::new(2).unwrap(),
                users,
                features: ProfileFeatures::default(),
            },
            storage: super::storage_tests::report(),
            cleanup: CleanupCount::default(),
            channels: vec![(
                ChannelId::new(1).unwrap(),
                ChannelName::new("général").unwrap(),
            )],
        }
    }

    fn answer<T>(&mut self, sent: Sent, value: T) -> Result<T, LinkError> {
        self.sent.push(sent);
        match &self.refusal {
            Some(error) => Err(error.clone()),
            None => Ok(value),
        }
    }

    fn outcome(&self) -> ConfigOutcome {
        ConfigOutcome {
            revision: ConfigRevision::from_bytes([8; 32]),
            changes: self.changes.clone(),
        }
    }
}

impl ConfigLink for FakeLink {
    async fn get_config(&mut self) -> Result<ServerConfig, LinkError> {
        let config = self.config.clone();
        self.answer(Sent::GetConfig, config)
    }

    async fn plan_config(
        &mut self,
        toml: ConfigText,
        base_revision: ConfigRevision,
    ) -> Result<ConfigOutcome, LinkError> {
        let outcome = self.outcome();
        self.answer(Sent::Plan(toml, base_revision), outcome)
    }

    async fn apply_config(
        &mut self,
        toml: ConfigText,
        base_revision: ConfigRevision,
        deletions: DeletionPolicy,
    ) -> Result<ConfigOutcome, LinkError> {
        let outcome = self.outcome();
        self.answer(Sent::Apply(toml, base_revision, deletions), outcome)
    }
}

impl ModerationLink for FakeLink {
    async fn kick(&mut self, user_id: UserId) -> Result<(), LinkError> {
        self.answer(Sent::Kick(user_id), ())
    }

    async fn ban(&mut self, user_id: UserId, duration: BanDuration) -> Result<(), LinkError> {
        self.answer(Sent::Ban(user_id, duration), ())
    }

    async fn unban(&mut self, public_key: PublicKey) -> Result<(), LinkError> {
        self.answer(Sent::Unban(public_key), ())
    }
}

impl PresenceLink for FakeLink {
    fn public_key(&self) -> PublicKey {
        key()
    }

    async fn presence(&mut self) -> Result<Presence, LinkError> {
        let presence = self.presence.clone();
        self.answer(Sent::Presence, presence)
    }
}

impl MemberLink for FakeLink {
    async fn profile(&mut self, user_id: UserId) -> Result<Profile, LinkError> {
        let found = self
            .profiles
            .iter()
            .find(|profile| profile.user_id == user_id)
            .cloned();
        self.sent.push(Sent::FetchProfile(user_id));
        match (&self.refusal, found) {
            (Some(error), _) => Err(error.clone()),
            (None, Some(profile)) => Ok(profile),
            (None, None) => Err(LinkError::Rejected(ErrorCode::NotFound)),
        }
    }
}

impl StorageLink for FakeLink {
    async fn fetch_storage(&mut self) -> Result<StorageReport, LinkError> {
        let storage = self.storage.clone();
        self.answer(Sent::FetchStorage, storage)
    }

    async fn plan_cleanup(&mut self, target: CleanupTarget) -> Result<CleanupCount, LinkError> {
        let count = self.cleanup;
        self.answer(Sent::PlanCleanup(target), count)
    }

    async fn apply_cleanup(
        &mut self,
        target: CleanupAction,
        deletions: DeletionPolicy,
    ) -> Result<CleanupCount, LinkError> {
        let count = self.cleanup;
        self.answer(Sent::ApplyCleanup(target, deletions), count)
    }

    fn channel_name(&self, channel_id: ChannelId) -> Option<ChannelName> {
        self.channels
            .iter()
            .find(|(id, _)| *id == channel_id)
            .map(|(_, name)| name.clone())
    }
}

//! In-memory storage, to test the logic without SQLite.

mod access;
mod avatars;
mod chat;
mod files;
mod gifs;
mod layout;
mod link_previews;
mod moderation;
mod profile;
mod provisioning;
mod reactions;
mod roles;
mod server_photo;
mod server_theme;
mod storage;
mod traces;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use disvoice_protocol::{
    AdminToken, BanExpiry, CategoryId, ChannelId, Id, Nickname, NicknameKey, Position, PublicKey,
    RoleId, Timestamp, UserId, VideoLimits,
};

use super::StoreError;
use crate::auth::admin_token::AdminTokenStore;
use crate::auth::login::{BanLookup, UserLookup, UserRecord, UserWriter};
use crate::bootstrap::{BootstrapStore, InitialLayout, InitialSettings, NewChannel};
use crate::channel_settings::OwnSettings;
use crate::channel_settings::fixtures::starting;
use crate::config::MaxUsers;
use crate::moderation::AdminKeys;
use crate::rights::fixtures::{self, Rank};
use crate::rights::{Accesses, Channels, Roles};
use crate::roles::{RolesReader, powers_in};
use crate::server_info::{
    Layout, LayoutStore, ServerSettings, SettingsStore, StoredCategory, StoredChannel,
};

/// Categories and channels, open to everyone unless a test says otherwise.
#[derive(Debug, Clone)]
struct MemoryLayout(Layout);

impl Default for MemoryLayout {
    fn default() -> Self {
        Self(Layout {
            defaults: starting(),
            ..Layout::default()
        })
    }
}

impl Deref for MemoryLayout {
    type Target = Layout;

    fn deref(&self) -> &Layout {
        &self.0
    }
}

impl DerefMut for MemoryLayout {
    fn deref_mut(&mut self) -> &mut Layout {
        &mut self.0
    }
}

/// In-memory database.
#[derive(Debug, Clone, Default)]
pub(crate) struct MemoryStore {
    users: Vec<UserRecord>,
    /// First connection of each user.
    joined: HashMap<UserId, Timestamp>,
    /// Last time each user was seen (F586).
    last_seen: HashMap<UserId, Timestamp>,
    /// Roles, the highest first.
    roles: roles::MemoryRoles,
    /// Roles given to each identity, known or not.
    holders: Vec<(PublicKey, RoleId)>,
    voice_mutes: Vec<PublicKey>,
    bans: Vec<(PublicKey, BanExpiry)>,
    /// Among them, those who came back after the end of their ban.
    returned: HashSet<PublicKey>,
    /// Since when everyone reads each channel, and when to compare it with the
    /// rights.
    access: Accesses,
    pace: access::Pace,
    settings: Option<ServerSettings>,
    admin_token: Option<AdminToken>,
    layout: MemoryLayout,
    messages: Vec<chat::StoredMessage>,
    read_states: HashMap<(UserId, ChannelId), disvoice_protocol::MessageId>,
    /// Reactions, from oldest to newest.
    reactions: Vec<(disvoice_protocol::MessageId, crate::chat::Reaction)>,
    /// Pinned messages.
    pins: BTreeSet<disvoice_protocol::MessageId>,
    /// Largest deleted message identifier, to never reuse it.
    highest_deleted_message_id: u64,
    /// Uploads, contents and files of the messages.
    files: files::MemoryFiles,
    /// Tagline and links of each user who set them.
    profiles: HashMap<UserId, profile::Parts>,
    /// Picture of each user who has one.
    avatars: HashMap<UserId, avatars::StoredAvatar>,
    /// Pictures given so far, of members and of the server, to draw a new
    /// identifier.
    avatars_drawn: u64,
    /// Picture of the server, if it has one.
    server_photo: Option<crate::server_photo::StoredPhoto>,
    /// Theme of the server, if it has one.
    server_theme: server_theme::MemoryTheme,
    /// Domains allowed and blocked for the link previews (F398).
    preview_domains: crate::link_preview::domains::DomainLists,
    /// Link preview of each message that has one.
    previews:
        std::collections::BTreeMap<disvoice_protocol::MessageId, link_previews::MemoryPreview>,
}

impl MemoryStore {
    /// Database whose admin token is pending.
    pub(crate) fn with_admin_token(token: AdminToken) -> Self {
        Self {
            admin_token: Some(token),
            ..Self::default()
        }
    }

    /// Bans an identity, known or not.
    pub(crate) fn ban(&mut self, key: PublicKey, expiry: BanExpiry) {
        self.bans.push((key, expiry));
        self.follow_rights().unwrap();
    }

    /// Declares an admin key, known or not.
    pub(crate) fn declare_admin(&mut self, key: PublicKey) {
        self.give(key, Rank::Admin);
    }

    /// Gives a role to an identity, known or not.
    pub(crate) fn give(&mut self, key: PublicKey, rank: Rank) {
        self.holders.extend(rank.role().map(|role| (key, role)));
        self.follow_rights().unwrap();
    }

    /// May this known user do everything?
    pub(crate) fn is_admin(&self, user: UserId) -> bool {
        powers_in(self, user).unwrap().is_admin()
    }

    /// Last time a user was seen.
    pub(crate) fn last_seen(&self, user: UserId) -> Option<Timestamp> {
        self.last_seen.get(&user).copied()
    }

    fn next_id<M>(count: usize) -> Result<Id<M>, StoreError> {
        Id::new(count as u64 + 1).map_err(|error| StoreError::Corrupt(error.to_string()))
    }

    fn push_channels(
        &mut self,
        category: Option<CategoryId>,
        channels: &[NewChannel],
    ) -> Result<(), StoreError> {
        for (index, channel) in channels.iter().enumerate() {
            let id: ChannelId = Self::next_id(self.layout.channels.len())?;
            self.layout.channels.push(StoredChannel {
                id,
                category_id: category,
                name: channel.name.clone(),
                channel_type: channel.channel_type,
                position: Position(index as u32),
                own: OwnSettings::default(),
            });
        }
        Ok(())
    }
}

impl UserLookup for MemoryStore {
    fn user_by_key(&self, key: &PublicKey) -> Result<Option<UserRecord>, StoreError> {
        Ok(self.users.iter().find(|u| u.public_key == *key).cloned())
    }

    fn user_by_nickname(&self, key: &NicknameKey) -> Result<Option<UserRecord>, StoreError> {
        Ok(self
            .users
            .iter()
            .find(|u| u.nickname.key() == *key)
            .cloned())
    }
}

impl UserWriter for MemoryStore {
    fn create_user(
        &mut self,
        key: &PublicKey,
        nickname: &Nickname,
        now: Timestamp,
    ) -> Result<UserRecord, StoreError> {
        let user = UserRecord {
            id: Self::next_id(self.users.len())?,
            public_key: *key,
            nickname: nickname.clone(),
        };
        self.users.push(user.clone());
        self.joined.insert(user.id, now);
        self.last_seen.insert(user.id, now);
        self.follow_rights()?;
        Ok(user)
    }

    fn record_last_seen(&mut self, user: UserId, at: Timestamp) -> Result<(), StoreError> {
        self.last_seen.insert(user, at);
        Ok(())
    }
}

impl RolesReader for MemoryStore {
    fn roles_now(&self) -> Result<Arc<Roles>, StoreError> {
        let given = self.users.iter().flat_map(|user| {
            let held = self.holders.iter();
            let held = held.filter(|(key, _)| *key == user.public_key);
            let held = held.map(|(_, role)| (user.id, Some(*role)));
            held.chain([(user.id, None)])
        });
        Ok(Arc::new(Roles::new(self.roles.0.clone(), given)))
    }
}

impl BanLookup for MemoryStore {
    fn ban_of(&self, key: &PublicKey) -> Result<Option<BanExpiry>, StoreError> {
        Ok(self
            .bans
            .iter()
            .find(|(banned, _)| banned == key)
            .map(|(_, expiry)| *expiry))
    }
}

impl AdminTokenStore for MemoryStore {
    fn pending_admin_token(&self) -> Result<Option<AdminToken>, StoreError> {
        Ok(self.admin_token)
    }

    fn consume_admin_token(&mut self, user: UserId, now: Timestamp) -> Result<(), StoreError> {
        self.admin_token = None;
        let key = self
            .users
            .iter()
            .find(|u| u.id == user)
            .map(|u| u.public_key);
        match key {
            Some(key) => self.add_admin_key(&key, now),
            None => Ok(()),
        }
    }
}

impl BootstrapStore for MemoryStore {
    fn is_initialized(&self) -> Result<bool, StoreError> {
        Ok(self.settings.is_some())
    }

    fn initialize(
        &mut self,
        settings: &InitialSettings,
        layout: &InitialLayout,
    ) -> Result<(), StoreError> {
        self.settings = Some(ServerSettings {
            name: settings.name.clone(),
            password: settings.password.clone(),
            max_users: MaxUsers::DEFAULT,
            video: VideoLimits::default(),
            priority_attenuation: disvoice_protocol::PriorityAttenuation::DEFAULT,
            limits: crate::files::default_limits(),
            gif_library: disvoice_protocol::GifLibraryState::Enabled,
            profile_features: disvoice_protocol::ProfileFeatures::default(),
            direct: crate::server_info::DirectFeatures::default(),
            direct_keep: disvoice_protocol::Retention::Forever,
            server_photo: disvoice_protocol::FeatureState::Enabled,
            link_previews: disvoice_protocol::FeatureState::Enabled,
            playback: crate::playback::settings::PlaybackSettings::default(),
        });
        self.admin_token = Some(settings.admin_token);
        self.roles = roles::MemoryRoles(fixtures::initial());
        self.push_channels(None, &layout.channels)?;
        for (index, category) in layout.categories.iter().enumerate() {
            let id: CategoryId = Self::next_id(self.layout.categories.len())?;
            self.layout.categories.push(StoredCategory {
                id,
                name: category.name.clone(),
                position: Position(index as u32),
                own: OwnSettings::default(),
            });
            self.push_channels(Some(id), &category.channels)?;
        }
        self.follow_rights()
    }
}

impl SettingsStore for MemoryStore {
    fn server_settings(&self) -> Result<ServerSettings, StoreError> {
        self.settings.clone().ok_or(StoreError::NotInitialized)
    }
}

impl LayoutStore for MemoryStore {
    fn layout(&self) -> Result<Layout, StoreError> {
        Ok(self.layout.0.clone())
    }

    fn channels_now(&self) -> Result<Arc<Channels>, StoreError> {
        let roles = self.roles_now()?;
        Ok(Arc::new(Channels::new(self.layout()?, &roles)))
    }
}

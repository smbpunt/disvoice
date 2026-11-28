//! Stockage en mémoire, pour tester la logique sans SQLite.

mod chat;
mod layout;
mod moderation;

use std::collections::HashMap;

use disvoice_protocol::{
    AdminToken, BanExpiry, CategoryId, CategoryInfo, ChannelAudience, ChannelId, ChannelInfo,
    HistoryMode, Id, Nickname, NicknameKey, Position, PublicKey, Role, Timestamp, UserId,
};

use super::StoreError;
use crate::auth::admin_token::AdminTokenStore;
use crate::auth::login::{BanLookup, UserLookup, UserRecord, UserWriter};
use crate::bootstrap::{BootstrapStore, InitialLayout, InitialSettings, NewChannel};
use crate::rights::HistoryFloor;
use crate::server_info::{Layout, LayoutStore, ServerSettings, SettingsStore};

/// Base en mémoire.
#[derive(Debug, Default)]
pub(crate) struct MemoryStore {
    users: Vec<UserRecord>,
    bans: Vec<(UserId, BanExpiry)>,
    settings: Option<ServerSettings>,
    admin_token: Option<AdminToken>,
    layout: Layout,
    messages: Vec<chat::StoredMessage>,
    read_states: HashMap<(UserId, ChannelId), disvoice_protocol::MessageId>,
    /// Plus grand identifiant de message supprimé, pour ne jamais le réutiliser.
    highest_deleted_message_id: u64,
}

impl MemoryStore {
    /// Base dont le jeton admin est en attente.
    pub(crate) fn with_admin_token(token: AdminToken) -> Self {
        Self {
            admin_token: Some(token),
            ..Self::default()
        }
    }

    /// Bannit un utilisateur.
    pub(crate) fn ban(&mut self, user: UserId, expiry: BanExpiry) {
        self.bans.push((user, expiry));
    }

    /// Rôle enregistré d'un utilisateur.
    pub(crate) fn role_of(&self, user: UserId) -> Option<Role> {
        self.users.iter().find(|u| u.id == user).map(|u| u.role)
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
            self.layout.channels.push(ChannelInfo {
                id,
                category_id: category,
                name: channel.name.clone(),
                kind: channel.kind,
                position: Position(index as u32),
                history: HistoryMode::default(),
                audience: ChannelAudience::default(),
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
        _: Timestamp,
    ) -> Result<UserRecord, StoreError> {
        let user = UserRecord {
            id: Self::next_id(self.users.len())?,
            public_key: *key,
            nickname: nickname.clone(),
            role: Role::Member,
            history_floor: HistoryFloor::new(self.last_message_id()),
        };
        self.users.push(user.clone());
        Ok(user)
    }

    fn record_login(
        &mut self,
        user: UserId,
        nickname: &Nickname,
        _: Timestamp,
    ) -> Result<(), StoreError> {
        if let Some(record) = self.users.iter_mut().find(|u| u.id == user) {
            record.nickname = nickname.clone();
        }
        Ok(())
    }
}

impl BanLookup for MemoryStore {
    fn ban_of(&self, user: UserId) -> Result<Option<BanExpiry>, StoreError> {
        Ok(self
            .bans
            .iter()
            .find(|(id, _)| *id == user)
            .map(|(_, expiry)| *expiry))
    }
}

impl AdminTokenStore for MemoryStore {
    fn pending_admin_token(&self) -> Result<Option<AdminToken>, StoreError> {
        Ok(self.admin_token)
    }

    fn consume_admin_token(&mut self, user: UserId) -> Result<(), StoreError> {
        self.admin_token = None;
        if let Some(record) = self.users.iter_mut().find(|u| u.id == user) {
            record.role = Role::Admin;
        }
        Ok(())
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
        });
        self.admin_token = Some(settings.admin_token);
        self.push_channels(None, &layout.channels)?;
        for (index, category) in layout.categories.iter().enumerate() {
            let id: CategoryId = Self::next_id(self.layout.categories.len())?;
            self.layout.categories.push(CategoryInfo {
                id,
                name: category.name.clone(),
                position: Position(index as u32),
            });
            self.push_channels(Some(id), &category.channels)?;
        }
        Ok(())
    }
}

impl SettingsStore for MemoryStore {
    fn server_settings(&self) -> Result<ServerSettings, StoreError> {
        self.settings.clone().ok_or(StoreError::NotInitialized)
    }
}

impl LayoutStore for MemoryStore {
    fn layout(&self) -> Result<Layout, StoreError> {
        Ok(self.layout.clone())
    }
}

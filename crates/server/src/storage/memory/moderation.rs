//! Admin keys, bans and settings in memory.

use disvoice_protocol::{
    FeatureState, PublicKey, RoleId, ServerMute, ServerName, Timestamp, UserId, VideoLimits,
};

use super::MemoryStore;
use crate::administration::{LimitsWriter, SettingsWriter};
use crate::auth::login::UserRecord;
use crate::auth::password::PasswordDigest;
use crate::config::MaxUsers;
use crate::moderation::{
    AdminKeys, BanList, BanRecord, BanWriter, KeyBan, MuteStore, UserDirectory,
};
use crate::playback::settings::{CompanionKey, PlaybackSettingsWriter};
use crate::rights::fixtures;
use crate::server_info::ServerSettings;
use crate::storage::StoreError;

/// The role of the admins.
fn admin() -> RoleId {
    fixtures::id(fixtures::ADMIN)
}

impl MemoryStore {
    pub(super) fn settings_mut(&mut self) -> Result<&mut ServerSettings, StoreError> {
        self.settings.as_mut().ok_or(StoreError::NotInitialized)
    }
}

impl UserDirectory for MemoryStore {
    fn user_by_id(&self, id: UserId) -> Result<Option<UserRecord>, StoreError> {
        Ok(self.users.iter().find(|user| user.id == id).cloned())
    }
}

impl AdminKeys for MemoryStore {
    fn admin_keys(&self) -> Result<Vec<PublicKey>, StoreError> {
        let admins = self.holders.iter().filter(|(_, role)| *role == admin());
        let mut keys: Vec<PublicKey> = admins.map(|(key, _)| *key).collect();
        keys.sort_by_key(|key| *key.as_bytes());
        Ok(keys)
    }

    fn add_admin_key(&mut self, key: &PublicKey, _: Timestamp) -> Result<(), StoreError> {
        if !self.holders.contains(&(*key, admin())) {
            self.holders.push((*key, admin()));
        }
        self.follow_rights()
    }

    fn remove_admin_key(&mut self, key: &PublicKey) -> Result<(), StoreError> {
        self.holders.retain(|held| *held != (*key, admin()));
        self.follow_rights()
    }
}

impl BanWriter for MemoryStore {
    fn record_ban(&mut self, ban: &BanRecord) -> Result<(), StoreError> {
        self.bans.retain(|(key, _)| *key != ban.public_key);
        self.bans.push((ban.public_key, ban.expiry));
        self.returned.remove(&ban.public_key);
        if !ban.takes_effect() {
            self.returned.insert(ban.public_key);
        }
        self.follow_rights()
    }

    fn remove_ban(&mut self, key: &PublicKey) -> Result<bool, StoreError> {
        let before = self.bans.len();
        self.bans.retain(|(banned, _)| banned != key);
        self.follow_rights()?;
        Ok(self.bans.len() < before)
    }

    fn end_ban(&mut self, key: &PublicKey) -> Result<(), StoreError> {
        self.returned.insert(*key);
        self.follow_rights()
    }
}

impl BanList for MemoryStore {
    fn bans(&self) -> Result<Vec<KeyBan>, StoreError> {
        let mut bans: Vec<KeyBan> = self
            .bans
            .iter()
            .map(|(public_key, expiry)| KeyBan {
                public_key: *public_key,
                expiry: *expiry,
            })
            .collect();
        bans.sort_by_key(|ban| *ban.public_key.as_bytes());
        Ok(bans)
    }
}

impl MuteStore for MemoryStore {
    fn set_voice_mute(
        &mut self,
        key: &PublicKey,
        state: ServerMute,
        _: Timestamp,
    ) -> Result<(), StoreError> {
        self.voice_mutes.retain(|muted| muted != key);
        if state == ServerMute::Muted {
            self.voice_mutes.push(*key);
        }
        Ok(())
    }

    fn muted_users(&self) -> Result<Vec<UserId>, StoreError> {
        let mut users: Vec<UserId> = self
            .users
            .iter()
            .filter(|user| self.voice_mutes.contains(&user.public_key))
            .map(|user| user.id)
            .collect();
        users.sort();
        Ok(users)
    }
}

impl SettingsWriter for MemoryStore {
    fn set_server_name(&mut self, name: &ServerName) -> Result<(), StoreError> {
        self.settings_mut()?.name = name.clone();
        Ok(())
    }

    fn set_server_password(&mut self, digest: Option<&PasswordDigest>) -> Result<(), StoreError> {
        self.settings_mut()?.password = digest.cloned();
        Ok(())
    }
}

impl LimitsWriter for MemoryStore {
    fn set_max_users(&mut self, max_users: MaxUsers) -> Result<(), StoreError> {
        self.settings_mut()?.max_users = max_users;
        Ok(())
    }

    fn set_video_limits(&mut self, limits: VideoLimits) -> Result<(), StoreError> {
        self.settings_mut()?.video = limits;
        Ok(())
    }

    fn set_priority_attenuation(
        &mut self,
        attenuation: disvoice_protocol::PriorityAttenuation,
    ) -> Result<(), StoreError> {
        self.settings_mut()?.priority_attenuation = attenuation;
        Ok(())
    }

    fn set_storage_limits(
        &mut self,
        limits: disvoice_protocol::StorageLimits,
    ) -> Result<(), StoreError> {
        self.settings_mut()?.limits = limits;
        Ok(())
    }

    fn set_gif_library(
        &mut self,
        state: disvoice_protocol::GifLibraryState,
    ) -> Result<(), StoreError> {
        self.settings_mut()?.gif_library = state;
        Ok(())
    }
}

impl PlaybackSettingsWriter for MemoryStore {
    fn set_playback_state(&mut self, state: FeatureState) -> Result<(), StoreError> {
        self.settings_mut()?.playback.state = state;
        Ok(())
    }

    fn set_companion_key(&mut self, key: Option<CompanionKey>) -> Result<(), StoreError> {
        self.settings_mut()?.playback.companion_key = key;
        Ok(())
    }
}

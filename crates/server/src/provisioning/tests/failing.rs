//! All or nothing: a storage that fails at the n-th write, for each
//! n, leaves the database intact.

use std::sync::Arc;

use disvoice_protocol::{
    CategoryId, CategoryName, ChannelId, Position, PublicKey, RoleId, ServerName, Timestamp,
};

use super::*;
use crate::administration::{LimitsWriter, SettingsWriter};
use crate::auth::password::PasswordDigest;
use crate::channel_settings::DefaultSettings;
use crate::config::MaxUsers;
use crate::layout::{CategoryWriter, ChannelDraft, ChannelWriter, DefaultsWriter};
use crate::link_preview::domains::DomainLists;
use crate::link_preview::settings::PreviewSettingsWriter;
use crate::moderation::{BanRecord, BanWriter};
use crate::playback::settings::{CompanionKey, PlaybackSettingsWriter};
use crate::provisioning::{apply, plan_text, read_state};
use crate::rights::{Channels, Role, Roles};
use crate::roles::{NewRole, RolesReader, RolesWriter};
use crate::server_info::{Layout, LayoutStore, StoredCategory, StoredChannel};
use crate::storage::memory::MemoryStore;
use crate::storage::{SqliteStore, StoreError};

/// Delegates to the storage, but refuses any write after `left` successes.
struct Failing<'a, S> {
    inner: &'a mut S,
    left: usize,
}

impl<S> Failing<'_, S> {
    fn spend(&mut self) -> Result<(), StoreError> {
        if self.left == 0 {
            return Err(StoreError::Unavailable);
        }
        self.left -= 1;
        Ok(())
    }
}

impl<S: LayoutStore> LayoutStore for Failing<'_, S> {
    fn layout(&self) -> Result<Layout, StoreError> {
        self.inner.layout()
    }
    fn channels_now(&self) -> Result<Arc<Channels>, StoreError> {
        self.inner.channels_now()
    }
}

impl<S: RolesReader> RolesReader for Failing<'_, S> {
    fn roles_now(&self) -> Result<Arc<Roles>, StoreError> {
        self.inner.roles_now()
    }
}

impl<S: RolesWriter> RolesWriter for Failing<'_, S> {
    fn insert_role(&mut self, role: &NewRole) -> Result<RoleId, StoreError> {
        self.spend()?;
        self.inner.insert_role(role)
    }
    fn save_roles(&mut self, roles: &[Role]) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.save_roles(roles)
    }
    fn delete_role(&mut self, id: RoleId) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.delete_role(id)
    }
}

impl<S: CategoryWriter> CategoryWriter for Failing<'_, S> {
    fn insert_category(
        &mut self,
        name: &CategoryName,
        position: Position,
    ) -> Result<CategoryId, StoreError> {
        self.spend()?;
        self.inner.insert_category(name, position)
    }
    fn save_categories(&mut self, categories: &[StoredCategory]) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.save_categories(categories)
    }
    fn delete_category(&mut self, id: CategoryId) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.delete_category(id)
    }
}

impl<S: ChannelWriter> ChannelWriter for Failing<'_, S> {
    fn insert_channel(&mut self, draft: &ChannelDraft) -> Result<ChannelId, StoreError> {
        self.spend()?;
        self.inner.insert_channel(draft)
    }
    fn save_channels(&mut self, channels: &[StoredChannel]) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.save_channels(channels)
    }
    fn delete_channel(&mut self, id: ChannelId) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.delete_channel(id)
    }
}

impl<S: DefaultsWriter> DefaultsWriter for Failing<'_, S> {
    fn save_defaults(&mut self, defaults: &DefaultSettings) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.save_defaults(defaults)
    }
}

impl<S: AdminKeys> AdminKeys for Failing<'_, S> {
    fn admin_keys(&self) -> Result<Vec<PublicKey>, StoreError> {
        self.inner.admin_keys()
    }
    fn add_admin_key(&mut self, key: &PublicKey, now: Timestamp) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.add_admin_key(key, now)
    }
    fn remove_admin_key(&mut self, key: &PublicKey) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.remove_admin_key(key)
    }
}

impl<S: BanWriter> BanWriter for Failing<'_, S> {
    fn record_ban(&mut self, ban: &BanRecord) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.record_ban(ban)
    }
    fn remove_ban(&mut self, key: &PublicKey) -> Result<bool, StoreError> {
        self.spend()?;
        self.inner.remove_ban(key)
    }
    fn end_ban(&mut self, key: &PublicKey) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.end_ban(key)
    }
}

impl<S: SettingsWriter> SettingsWriter for Failing<'_, S> {
    fn set_server_name(&mut self, name: &ServerName) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.set_server_name(name)
    }
    fn set_server_password(&mut self, digest: Option<&PasswordDigest>) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.set_server_password(digest)
    }
}

impl<S: LimitsWriter> LimitsWriter for Failing<'_, S> {
    fn set_max_users(&mut self, max_users: MaxUsers) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.set_max_users(max_users)
    }
    fn set_video_limits(
        &mut self,
        limits: disvoice_protocol::VideoLimits,
    ) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.set_video_limits(limits)
    }
    fn set_priority_attenuation(
        &mut self,
        attenuation: disvoice_protocol::PriorityAttenuation,
    ) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.set_priority_attenuation(attenuation)
    }
    fn set_storage_limits(
        &mut self,
        limits: disvoice_protocol::StorageLimits,
    ) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.set_storage_limits(limits)
    }
    fn set_gif_library(
        &mut self,
        state: disvoice_protocol::GifLibraryState,
    ) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.set_gif_library(state)
    }
}

impl<S: crate::direct::DirectFeaturesWriter> crate::direct::DirectFeaturesWriter
    for Failing<'_, S>
{
    fn set_direct_features(
        &mut self,
        features: crate::server_info::DirectFeatures,
    ) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.set_direct_features(features)
    }

    fn set_direct_keep(&mut self, keep: disvoice_protocol::Retention) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.set_direct_keep(keep)
    }
}

impl<S: crate::server_photo::ServerPhotoSwitch> crate::server_photo::ServerPhotoSwitch
    for Failing<'_, S>
{
    fn set_server_photo_state(
        &mut self,
        state: disvoice_protocol::FeatureState,
    ) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.set_server_photo_state(state)
    }
}

impl<S: PreviewSettingsWriter> PreviewSettingsWriter for Failing<'_, S> {
    fn set_preview_state(
        &mut self,
        state: disvoice_protocol::FeatureState,
    ) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.set_preview_state(state)
    }

    fn set_preview_domains(&mut self, domains: &DomainLists) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.set_preview_domains(domains)
    }
}

impl<S: PlaybackSettingsWriter> PlaybackSettingsWriter for Failing<'_, S> {
    fn set_playback_state(
        &mut self,
        state: disvoice_protocol::FeatureState,
    ) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.set_playback_state(state)
    }

    fn set_companion_key(&mut self, key: Option<CompanionKey>) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.set_companion_key(key)
    }
}

impl<S: crate::profile::ProfileFeaturesWriter> crate::profile::ProfileFeaturesWriter
    for Failing<'_, S>
{
    fn set_profile_features(
        &mut self,
        features: disvoice_protocol::ProfileFeatures,
    ) -> Result<(), StoreError> {
        self.spend()?;
        self.inner.set_profile_features(features)
    }
}

/// For each write of the complete plan, a failure at that point leaves the
/// database exactly as before; without failure, the plan passes.
fn all_or_nothing<S: Store>(mut store: S) {
    let before = read_state(&store, &network()).unwrap();
    let counts = store.message_counts().unwrap();
    let base = revision(&store);
    let planned = plan_text(
        &store,
        (&network(), crate::files::TotalQuota::Settings),
        &super::scenarios::full_target(),
        base,
        Timestamp(0),
    )
    .unwrap();
    let stamp = Stamp {
        now: Timestamp(5),
        author: None,
    };
    let mut writes = 0;
    loop {
        let result = store.atomically(|inner| {
            let mut failing = Failing {
                inner,
                left: writes,
            };
            apply::apply(&mut failing, &planned.plan, &planned.target, stamp)
        });
        if result.is_ok() {
            break;
        }
        assert_eq!(
            read_state(&store, &network()).unwrap(),
            before,
            "failure after {writes} writes"
        );
        assert_eq!(store.message_counts().unwrap(), counts);
        writes += 1;
        assert!(writes < 50, "the plan should have succeeded");
    }
    assert!(writes > 5, "only {writes} writes");
    assert_ne!(read_state(&store, &network()).unwrap(), before);
}

#[test]
fn application_is_all_or_nothing_in_memory() {
    all_or_nothing(seeded(MemoryStore::default()));
}

#[test]
fn application_is_all_or_nothing_in_sqlite() {
    all_or_nothing(seeded(SqliteStore::open_in_memory().unwrap()));
}

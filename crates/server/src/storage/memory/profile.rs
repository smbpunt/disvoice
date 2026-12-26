//! Profiles in memory: nickname, arrival, number of messages, tagline,
//! links and the parts enabled.

use disvoice_protocol::{
    MemberCount, Nickname, ProfileFeatures, ProfileLinks, Tagline, Timestamp, UserId,
};

use super::MemoryStore;
use crate::profile::{
    MemberCounter, MemberStats, NicknameWriter, ProfileFeaturesWriter, ProfilePartsReader,
    ProfilePartsWriter,
};
use crate::storage::StoreError;

/// Tagline and links of a user.
#[derive(Debug, Clone, Default)]
pub(super) struct Parts {
    tagline: Option<Tagline>,
    links: ProfileLinks,
}

/// Count as a protocol value.
fn count(value: usize) -> Result<MemberCount, StoreError> {
    let value = u64::try_from(value).map_err(|error| StoreError::Corrupt(error.to_string()))?;
    MemberCount::new(value).map_err(|error| StoreError::Corrupt(error.to_string()))
}

impl MemberCounter for MemoryStore {
    fn member_count(&self) -> Result<MemberCount, StoreError> {
        count(self.users.len())
    }
}

impl MemberStats for MemoryStore {
    fn member_since(&self, user: UserId) -> Result<Timestamp, StoreError> {
        let joined = self.joined.get(&user).copied();
        joined.ok_or_else(|| StoreError::Corrupt(format!("user {user} without arrival")))
    }

    fn message_count(&self, user: UserId) -> Result<MemberCount, StoreError> {
        let own = self.messages.iter().filter(|m| m.author_id == user);
        count(own.filter(|m| m.note.is_none()).count())
    }
}

impl NicknameWriter for MemoryStore {
    fn set_nickname(&mut self, user: UserId, nickname: &Nickname) -> Result<(), StoreError> {
        if let Some(record) = self.users.iter_mut().find(|record| record.id == user) {
            record.nickname = nickname.clone();
        }
        Ok(())
    }
}

impl ProfilePartsReader for MemoryStore {
    fn tagline(&self, user: UserId) -> Result<Option<Tagline>, StoreError> {
        Ok(self
            .profiles
            .get(&user)
            .and_then(|parts| parts.tagline.clone()))
    }

    fn links(&self, user: UserId) -> Result<ProfileLinks, StoreError> {
        let links = self.profiles.get(&user).map(|parts| parts.links.clone());
        Ok(links.unwrap_or_default())
    }
}

impl ProfilePartsWriter for MemoryStore {
    fn write_tagline(&mut self, user: UserId, tagline: Option<&Tagline>) -> Result<(), StoreError> {
        self.profiles.entry(user).or_default().tagline = tagline.cloned();
        Ok(())
    }

    fn write_links(&mut self, user: UserId, links: &ProfileLinks) -> Result<(), StoreError> {
        self.profiles.entry(user).or_default().links = links.clone();
        Ok(())
    }
}

impl crate::direct::DirectFeaturesWriter for MemoryStore {
    fn set_direct_features(
        &mut self,
        features: crate::server_info::DirectFeatures,
    ) -> Result<(), StoreError> {
        self.settings_mut()?.direct = features;
        Ok(())
    }

    fn set_direct_keep(&mut self, keep: disvoice_protocol::Retention) -> Result<(), StoreError> {
        self.settings_mut()?.direct_keep = keep;
        Ok(())
    }
}

impl ProfileFeaturesWriter for MemoryStore {
    fn set_profile_features(&mut self, features: ProfileFeatures) -> Result<(), StoreError> {
        self.settings_mut()?.profile_features = features;
        Ok(())
    }
}

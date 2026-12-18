//! Profiles in memory: nickname, arrival and number of messages.

use disvoice_protocol::{MemberCount, Nickname, Timestamp, UserId};

use super::MemoryStore;
use crate::profile::{MemberCounter, MemberStats, NicknameWriter};
use crate::storage::StoreError;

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
        count(self.messages.iter().filter(|m| m.author_id == user).count())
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

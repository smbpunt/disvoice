//! Profile pictures in memory, like in SQLite: content, identifier and size
//! of each member who has one; the identifier is a counter, never reused.

use disvoice_protocol::{AvatarId, AvatarSize, UserId};

use super::MemoryStore;
use crate::files::BlobHash;
use crate::profile::{AvatarReader, AvatarWriter};
use crate::storage::StoreError;

/// Picture of a member.
#[derive(Debug, Clone)]
pub(super) struct StoredAvatar {
    pub(super) id: AvatarId,
    pub(super) content: BlobHash,
    pub(super) size: AvatarSize,
}

impl MemoryStore {
    /// Does a picture hold this content?
    pub(super) fn is_avatar(&self, hash: &BlobHash) -> bool {
        self.avatars.values().any(|avatar| avatar.content == *hash)
    }

    /// Bytes of the contents held by pictures, each content once.
    pub(super) fn avatars_bytes(&self) -> u64 {
        let blobs = self.files.blobs.iter();
        let held = blobs.filter(|(hash, _)| self.is_avatar(hash));
        held.map(|(_, size)| size).sum()
    }

    /// Size of the picture of `user`; 0 without one.
    pub(super) fn avatar_size(&self, user: UserId) -> u64 {
        self.avatars
            .get(&user)
            .map_or(0, |avatar| avatar.size.get())
    }
}

impl AvatarReader for MemoryStore {
    fn avatar_of(&self, user: UserId) -> Result<Option<AvatarId>, StoreError> {
        Ok(self.avatars.get(&user).map(|avatar| avatar.id.clone()))
    }

    fn avatar_content(&self, id: &AvatarId) -> Result<Option<(UserId, BlobHash)>, StoreError> {
        let mut avatars = self.avatars.iter();
        Ok(avatars
            .find(|(_, avatar)| avatar.id == *id)
            .map(|(owner, avatar)| (*owner, avatar.content.clone())))
    }
}

impl AvatarWriter for MemoryStore {
    fn put_avatar(
        &mut self,
        user: UserId,
        content: &BlobHash,
        size: AvatarSize,
    ) -> Result<AvatarId, StoreError> {
        self.avatars_drawn += 1;
        let id = AvatarId::new(format!("m{}", self.avatars_drawn))
            .map_err(|error| StoreError::Corrupt(error.to_string()))?;
        let avatar = StoredAvatar {
            id: id.clone(),
            content: content.clone(),
            size,
        };
        self.avatars.insert(user, avatar);
        Ok(id)
    }

    fn clear_avatar(&mut self, user: UserId) -> Result<bool, StoreError> {
        Ok(self.avatars.remove(&user).is_some())
    }
}

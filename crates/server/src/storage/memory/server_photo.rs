//! Picture of the server in memory, like in SQLite: content, identifier and
//! size; the identifier comes from the counter of the profile pictures,
//! never reused. Whether it is enabled lives in the settings.

use disvoice_protocol::{AvatarId, AvatarSize, FeatureState};

use super::MemoryStore;
use crate::files::BlobHash;
use crate::server_photo::{ServerPhotoReader, ServerPhotoSwitch, ServerPhotoWriter, StoredPhoto};
use crate::storage::StoreError;

impl MemoryStore {
    /// Does the picture of the server hold this content?
    pub(super) fn is_server_photo(&self, hash: &BlobHash) -> bool {
        self.server_photo
            .as_ref()
            .is_some_and(|photo| photo.content == *hash)
    }
}

impl ServerPhotoReader for MemoryStore {
    fn server_photo(&self) -> Result<Option<StoredPhoto>, StoreError> {
        Ok(self.server_photo.clone())
    }
}

impl ServerPhotoWriter for MemoryStore {
    fn put_server_photo(
        &mut self,
        content: &BlobHash,
        size: AvatarSize,
    ) -> Result<AvatarId, StoreError> {
        self.avatars_drawn += 1;
        let id = AvatarId::new(format!("s{}", self.avatars_drawn))
            .map_err(|error| StoreError::Corrupt(error.to_string()))?;
        self.server_photo = Some(StoredPhoto {
            id: id.clone(),
            content: content.clone(),
            size,
        });
        Ok(id)
    }

    fn clear_server_photo(&mut self) -> Result<bool, StoreError> {
        Ok(self.server_photo.take().is_some())
    }
}

impl ServerPhotoSwitch for MemoryStore {
    fn set_server_photo_state(&mut self, state: FeatureState) -> Result<(), StoreError> {
        self.settings_mut()?.server_photo = state;
        Ok(())
    }
}

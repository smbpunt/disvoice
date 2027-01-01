//! Link previews in memory, as in SQLite: one per message, leaving with
//! it, its pictures holding their contents.

use disvoice_protocol::{
    ChannelFormatting, ChatMessage, FeatureState, LinkPreview, MessageBody, MessageId,
    PreviewAddress, PreviewPictureId, PreviewUrl, Timestamp,
};

use super::MemoryStore;
use crate::files::BlobHash;
use crate::link_preview::domains::DomainLists;
use crate::link_preview::settings::{
    PreviewSettings, PreviewSettingsReader, PreviewSettingsWriter,
};
use crate::link_preview::store::{
    PictureOwner, PreviewLookup, PreviewRemover, PreviewSubjects, PreviewWriter, Subject,
};
use crate::link_preview::stored::{PreviewState, StoredPicture, StoredPreview};
use crate::link_preview::{first_link_of, frame};
use crate::server_info::LayoutStore;
use crate::storage::StoreError;

/// The preview of a message: its link, its state, and what it shows while
/// shown.
#[derive(Debug, Clone)]
pub(super) struct MemoryPreview {
    url: PreviewUrl,
    state: PreviewState,
    preview: Option<StoredPreview>,
}

impl MemoryStore {
    /// Are the link previews enabled? Not initialized: no preview.
    fn preview_state(&self) -> FeatureState {
        let settings = self.settings.as_ref();
        settings.map_or(FeatureState::Disabled, |settings| settings.link_previews)
    }

    /// Bytes of the contents of the preview pictures, each content once.
    pub(super) fn link_previews_bytes(&self) -> u64 {
        let held: std::collections::BTreeSet<&BlobHash> = self
            .previews
            .values()
            .filter_map(|found| found.preview.as_ref())
            .flat_map(|preview| preview.content.pictures())
            .map(|picture| &picture.hash)
            .collect();
        held.into_iter()
            .filter_map(|hash| self.files.blobs.get(hash))
            .sum()
    }

    /// Does a preview picture hold this content?
    pub(super) fn is_preview_picture(&self, hash: &BlobHash) -> bool {
        self.previews
            .values()
            .filter_map(|found| found.preview.as_ref())
            .any(|preview| {
                let pictures = preview.content.pictures();
                pictures.iter().any(|picture| picture.hash == *hash)
            })
    }

    /// The preview `message` goes with, as in SQLite: shown, previews
    /// enabled, and the message still fits in a frame with it.
    pub(super) fn shown_preview(&self, message: &ChatMessage) -> Option<LinkPreview> {
        if self.preview_state() == FeatureState::Disabled {
            return None;
        }
        let found = self.previews.get(&message.id)?;
        let preview = found.preview.as_ref()?.link_preview(&found.url)?;
        let mut with = message.clone();
        with.link_preview = Some(preview.clone());
        frame::fits(&with).then_some(preview)
    }

    fn formatting_of(&self, channel: disvoice_protocol::ChannelId) -> ChannelFormatting {
        let channels = self.channels_now();
        let rules = channels.as_ref().ok().and_then(|all| all.rules(channel));
        rules.map_or(ChannelFormatting::Enabled, |rules| rules.formatting)
    }
}

impl PreviewSettingsReader for MemoryStore {
    fn preview_settings(&self) -> Result<PreviewSettings, StoreError> {
        let domains = self.preview_domains.clone();
        Ok(PreviewSettings::new(self.preview_state(), domains))
    }
}

impl PreviewSettingsWriter for MemoryStore {
    fn set_preview_state(&mut self, state: FeatureState) -> Result<(), StoreError> {
        self.settings_mut()?.link_previews = state;
        Ok(())
    }

    fn set_preview_domains(&mut self, domains: &DomainLists) -> Result<(), StoreError> {
        self.preview_domains = domains.clone();
        Ok(())
    }
}

impl PreviewRemover for MemoryStore {
    fn remove_preview(&mut self, id: MessageId) -> Result<(), StoreError> {
        if let Some(found) = self.previews.get_mut(&id) {
            found.state = PreviewState::Removed;
            found.preview = None;
        }
        Ok(())
    }

    fn forget_preview(&mut self, id: MessageId) -> Result<(), StoreError> {
        self.previews.remove(&id);
        Ok(())
    }
}

impl PreviewSubjects for MemoryStore {
    fn preview_subject(&self, id: MessageId) -> Result<Option<Subject>, StoreError> {
        let Some(message) = self.messages.iter().find(|message| message.id == id) else {
            return Ok(None);
        };
        let body = message.body.as_ref().map_or("", MessageBody::as_str);
        Ok(Some(Subject {
            channel: message.channel_id,
            link: first_link_of(body, self.formatting_of(message.channel_id)),
            preview: self.previews.get(&id).map(|found| found.state),
        }))
    }
}

impl PreviewLookup for MemoryStore {
    fn reusable_preview(
        &self,
        address: &PreviewAddress,
        since: Timestamp,
    ) -> Result<Option<StoredPreview>, StoreError> {
        let mut newest = self.previews.values().rev().filter_map(|found| {
            let preview = found.preview.as_ref()?;
            (preview.address == *address && preview.loaded_at >= since).then_some(preview)
        });
        Ok(newest.next().cloned())
    }

    fn preview_picture(&self, id: &PreviewPictureId) -> Result<Option<PictureOwner>, StoreError> {
        for (message, found) in &self.previews {
            let Some(preview) = &found.preview else {
                continue;
            };
            let pictures = preview.content.pictures();
            let Some(picture) = pictures.iter().find(|picture| picture.id == *id) else {
                continue;
            };
            let Some(stored) = self.messages.iter().find(|stored| stored.id == *message) else {
                continue;
            };
            return Ok(Some(PictureOwner {
                message: *message,
                channel: stored.channel_id,
                hash: picture.hash.clone(),
            }));
        }
        Ok(None)
    }

    fn holds_preview_pictures(&self, id: MessageId) -> Result<bool, StoreError> {
        let found = self
            .previews
            .get(&id)
            .and_then(|found| found.preview.as_ref());
        Ok(found.is_some_and(|preview| !preview.content.pictures().is_empty()))
    }
}

impl PreviewWriter for MemoryStore {
    fn knows_blob(&self, hash: &BlobHash) -> Result<bool, StoreError> {
        Ok(self.files.blobs.contains_key(hash))
    }

    fn record_contents(&mut self, pictures: &[StoredPicture]) -> Result<(), StoreError> {
        for picture in pictures {
            let blobs = &mut self.files.blobs;
            blobs.entry(picture.hash.clone()).or_insert(picture.size);
        }
        Ok(())
    }

    fn insert_preview(
        &mut self,
        id: MessageId,
        url: &PreviewUrl,
        preview: &StoredPreview,
    ) -> Result<(), StoreError> {
        if self.previews.contains_key(&id) || !self.messages.iter().any(|m| m.id == id) {
            return Err(StoreError::Corrupt("preview of an unknown message".into()));
        }
        for picture in preview.content.pictures() {
            let blobs = &mut self.files.blobs;
            blobs.entry(picture.hash.clone()).or_insert(picture.size);
        }
        let stored = MemoryPreview {
            url: url.clone(),
            state: PreviewState::Shown,
            preview: Some(preview.clone()),
        };
        self.previews.insert(id, stored);
        Ok(())
    }
}

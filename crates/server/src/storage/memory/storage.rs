//! Storage in memory: bytes counted by the quotas, messages a cleanup may
//! remove, view of the storage, like in SQLite.

use std::collections::BTreeMap;

use disvoice_protocol::{
    ChannelId, ChannelStorage, DirectStorage, LARGEST_FILES, MAX_STORAGE_CHANNELS, StoredFile,
    UserId,
};

use super::MemoryStore;
use super::chat::StoredMessage;
use crate::cleanup::{Candidate, CleanupReader, Page, Reach, Reading, StorageReader, StorageUsage};
use crate::files::{Destination, UsageReader};
use crate::server_photo::ServerPhotoReader;
use crate::server_theme::background_bytes;
use crate::storage::StoreError;

impl MemoryStore {
    fn candidate(&self, message: &StoredMessage) -> Candidate {
        let files = self
            .files
            .files
            .iter()
            .filter(|file| file.message == message.id);
        Candidate {
            id: message.id,
            channel: message.channel_id,
            created_at: message.created_at,
            pinned: self.pins.contains(&message.id),
            has_text: message.body.is_some(),
            files: files
                .map(|file| (file.attachment.id, file.attachment.size.get()))
                .collect(),
        }
    }

    /// Size of the files of the messages of each channel, and their number.
    fn channel_files(&self) -> BTreeMap<ChannelId, (u64, u64)> {
        let mut sizes: BTreeMap<ChannelId, (u64, u64)> = BTreeMap::new();
        for file in &self.files.files {
            let message = self.messages.iter().find(|m| m.id == file.message);
            if let Some(message) = message {
                let entry = sizes.entry(message.channel_id).or_default();
                entry.0 += 1;
                entry.1 += file.attachment.size.get();
            }
        }
        sizes
    }
}

impl CleanupReader for MemoryStore {
    fn candidates(&self, reach: Reach, page: Page) -> Result<Reading, StoreError> {
        let mut messages: Vec<_> = self.messages.iter().map(|m| self.candidate(m)).collect();
        messages.sort_by_key(Candidate::cursor);
        let all = messages
            .into_iter()
            .filter(|c| page.after.is_none_or(|after| c.cursor() > after));
        let chosen: Vec<Candidate> = match reach {
            Reach::Nothing => Vec::new(),
            Reach::Channel(channel) => all.filter(|c| c.channel == channel).collect(),
            Reach::Retention {
                channel,
                before,
                messages_before,
            } => all
                .filter(|c| c.channel == channel && c.created_at < before)
                .filter(|c| {
                    !c.files.is_empty() || messages_before.is_some_and(|at| c.created_at < at)
                })
                .collect(),
            Reach::FilesBefore(before) => all
                .filter(|c| !c.files.is_empty() && c.created_at < before)
                .collect(),
            Reach::File(file) => all
                .filter(|c| c.files.iter().any(|(id, _)| *id == file))
                .collect(),
            // No conversation in memory: they are tested on SQLite.
            Reach::Conversations(_) => Vec::new(),
        };
        let size = page.size.unwrap_or(usize::MAX);
        Ok(Reading::of(chosen.into_iter().take(size).collect(), page))
    }
}

impl UsageReader for MemoryStore {
    fn stored_bytes(&self) -> Result<u64, StoreError> {
        Ok(self.files.blobs.values().sum())
    }

    fn server_usage(&self) -> Result<u64, StoreError> {
        let pending = self.files.uploads.iter().map(|upload| {
            let file = upload.file.is_none().then_some(upload.spec.size.get());
            let thumbnail = upload.spec.content.thumbnail_size().map(|size| size.get());
            let thumbnail = thumbnail.filter(|_| upload.thumbnail.is_none());
            file.unwrap_or(0) + thumbnail.unwrap_or(0)
        });
        Ok(self.stored_bytes()? + pending.sum::<u64>())
    }

    fn member_usage(&self, user: UserId) -> Result<u64, StoreError> {
        let authored = |message| {
            let mut messages = self.messages.iter();
            messages.any(|m| m.id == message && m.author_id == user)
        };
        let sent = self
            .files
            .files
            .iter()
            .filter(|file| authored(file.message));
        let sent: u64 = sent.map(|file| file.attachment.size.get()).sum();
        let uploads = self
            .files
            .uploads
            .iter()
            .filter(|upload| upload.owner.user == user)
            .filter(|upload| match upload.destination {
                Destination::Channel(_) | Destination::Avatar => true,
                Destination::GifLibrary
                | Destination::ServerPhoto
                | Destination::ThemeBackground => false,
            });
        let pending: u64 = uploads.map(|upload| upload.spec.size.get()).sum();
        Ok(sent + pending + self.avatar_size(user))
    }

    fn avatar_bytes(&self, user: UserId) -> Result<u64, StoreError> {
        Ok(self.avatar_size(user))
    }
}

/// The storage of the direct messages in memory, which has no conversation.
const NO_CONVERSATION: DirectStorage = DirectStorage {
    conversations: 0,
    messages: 0,
    files: 0,
    bytes: 0,
};

impl StorageReader for MemoryStore {
    fn storage_usage(&self) -> Result<StorageUsage, StoreError> {
        let files = self.channel_files();
        let mut channels: Vec<ChannelStorage> = self
            .layout
            .channels
            .iter()
            .map(|channel| {
                let messages = self.messages.iter().filter(|m| m.channel_id == channel.id);
                let (count, bytes) = files.get(&channel.id).copied().unwrap_or_default();
                ChannelStorage {
                    channel_id: channel.id,
                    messages: messages.count() as u64,
                    files: count,
                    bytes,
                }
            })
            .collect();
        channels.sort_by_key(|c| (std::cmp::Reverse((c.bytes, c.messages)), c.channel_id));
        channels.truncate(MAX_STORAGE_CHANNELS);
        let mut largest = Vec::new();
        for file in &self.files.files {
            let Some(message) = self.messages.iter().find(|m| m.id == file.message) else {
                continue;
            };
            largest.push(StoredFile {
                file_id: file.attachment.id,
                channel_id: message.channel_id,
                message_id: message.id,
                name: file.attachment.name.clone(),
                size: file.attachment.size,
                author_nickname: self.nickname_of(message.author_id)?,
                created_at: message.created_at,
            });
        }
        largest.sort_by_key(|file| (std::cmp::Reverse(file.size.get()), file.file_id));
        largest.truncate(LARGEST_FILES);
        Ok(StorageUsage {
            database_bytes: 0,
            files_bytes: self.stored_bytes()?,
            gif_library_bytes: self.library_bytes(),
            avatars_bytes: self.avatars_bytes(),
            server_photo_bytes: self.server_photo()?.map_or(0, |photo| photo.size.get()),
            server_theme_bytes: background_bytes(self)?,
            link_previews_bytes: self.link_previews_bytes(),
            direct: NO_CONVERSATION,
            channels,
            largest,
        })
    }
}

//! Uploads, contents and files of the messages in memory. The references of
//! a content are counted when asked, instead of by triggers.

use std::collections::BTreeMap;

use disvoice_protocol::{
    Attachment, ChannelId, FileId, FilePolicy, MessageId, UploadContent, UploadId,
};

use super::MemoryStore;
use crate::chat::{AttachmentWriter, Contents, StoredGif};
use crate::files::{
    BlobHash, BlobIndex, Destination, FileReader, Part, PendingUpload, Signature, StoredBlob,
    UploadDraft, UploadFilter, UploadReader, UploadWriter,
};
use crate::rights::SessionKey;
use crate::storage::StoreError;

/// File of a message, with its contents.
#[derive(Debug, Clone)]
pub(super) struct StoredFile {
    pub(super) message: MessageId,
    pub(super) attachment: Attachment,
    blob: BlobHash,
    thumbnail: Option<BlobHash>,
}

/// Files part of the memory store.
#[derive(Debug, Clone, Default)]
pub(super) struct MemoryFiles {
    pub(super) uploads: Vec<PendingUpload>,
    pub(super) files: Vec<StoredFile>,
    /// Known contents and their size.
    pub(super) blobs: BTreeMap<BlobHash, u64>,
    /// GIFs of the library, removed ones included.
    pub(super) gifs: Vec<super::gifs::MemoryGif>,
    /// Last identifiers given, never reused.
    last_upload: u64,
    last_file: u64,
}

fn corrupt(error: impl std::fmt::Display) -> StoreError {
    StoreError::Corrupt(error.to_string())
}

impl MemoryStore {
    /// Files of a message, in their order.
    pub(super) fn attachments_of(&self, message: MessageId) -> Vec<Attachment> {
        let files = self.files.files.iter();
        let own = files.filter(|file| file.message == message);
        own.map(|file| file.attachment.clone()).collect()
    }

    /// Forgets the files of the messages that no longer exist.
    pub(super) fn forget_orphan_files(&mut self) {
        let messages = &self.messages;
        let exists = |id: MessageId| messages.iter().any(|message| message.id == id);
        self.files.files.retain(|file| exists(file.message));
    }

    fn is_referenced(&self, hash: &BlobHash) -> bool {
        let by_upload = self.files.uploads.iter().any(|upload| {
            upload.file.as_ref() == Some(hash) || upload.thumbnail.as_ref() == Some(hash)
        });
        let by_file = self
            .files
            .files
            .iter()
            .any(|file| file.blob == *hash || file.thumbnail.as_ref() == Some(hash));
        by_upload
            || by_file
            || self.is_in_library(hash)
            || self.is_avatar(hash)
            || self.is_server_photo(hash)
            || self.is_theme_background(hash)
            || self.is_preview_picture(hash)
    }
}

impl UploadReader for MemoryStore {
    fn upload(&self, id: UploadId) -> Result<Option<PendingUpload>, StoreError> {
        let mut uploads = self.files.uploads.iter();
        Ok(uploads.find(|upload| upload.id == id).cloned())
    }

    fn pending_count(&self, owner: SessionKey) -> Result<usize, StoreError> {
        let uploads = self.files.uploads.iter();
        Ok(uploads.filter(|upload| upload.owner == owner).count())
    }
}

impl UploadWriter for MemoryStore {
    fn insert_upload(&mut self, draft: &UploadDraft) -> Result<UploadId, StoreError> {
        let id = UploadId::new(self.files.last_upload + 1).map_err(corrupt)?;
        self.files.last_upload = id.get();
        let upload = PendingUpload {
            id,
            owner: draft.owner,
            destination: draft.destination,
            spec: draft.spec.clone(),
            file: None,
            signature: Signature::Other,
            thumbnail: None,
            expires_at: draft.expires_at,
        };
        self.files.uploads.push(upload);
        Ok(id)
    }

    fn record_part(
        &mut self,
        id: UploadId,
        part: Part,
        (hash, size): (&BlobHash, u64),
        signature: Signature,
    ) -> Result<(), StoreError> {
        self.files.blobs.entry(hash.clone()).or_insert(size);
        let mut uploads = self.files.uploads.iter_mut();
        if let Some(upload) = uploads.find(|upload| upload.id == id) {
            match part {
                Part::File if upload.file.is_none() => {
                    upload.file = Some(hash.clone());
                    upload.signature = signature;
                }
                Part::Thumbnail if upload.thumbnail.is_none() => {
                    upload.thumbnail = Some(hash.clone());
                }
                Part::File | Part::Thumbnail => {}
            }
        }
        Ok(())
    }

    fn remove_uploads(&mut self, which: UploadFilter) -> Result<Vec<UploadId>, StoreError> {
        let selected = |upload: &PendingUpload| match which {
            UploadFilter::One(id) => upload.id == id,
            UploadFilter::Session(owner) => upload.owner == owner,
            UploadFilter::ExpiredAt(now) => upload.expires_at <= now,
            UploadFilter::Departure { user, channel } => {
                upload.owner.user == user && upload.destination == Destination::Channel(channel)
            }
            UploadFilter::All => true,
        };
        let removed = self.files.uploads.iter().filter(|entry| selected(entry));
        let removed: Vec<UploadId> = removed.map(|upload| upload.id).collect();
        self.files.uploads.retain(|entry| !selected(entry));
        Ok(removed)
    }
}

impl BlobIndex for MemoryStore {
    fn take_unreferenced(&mut self) -> Result<Vec<BlobHash>, StoreError> {
        let known: Vec<BlobHash> = self.files.blobs.keys().cloned().collect();
        let unreferenced: Vec<BlobHash> = known
            .into_iter()
            .filter(|hash| !self.is_referenced(hash))
            .collect();
        for hash in &unreferenced {
            self.files.blobs.remove(hash);
        }
        Ok(unreferenced)
    }

    fn blob_hashes(&self) -> Result<Vec<BlobHash>, StoreError> {
        Ok(self.files.blobs.keys().cloned().collect())
    }
}

impl FileReader for MemoryStore {
    fn file_policy(&self, channel: ChannelId) -> Result<Option<FilePolicy>, StoreError> {
        let mut channels = self.layout.channels.iter();
        Ok(channels
            .find(|known| known.id == channel)
            .map(|known| known.files))
    }

    fn stored_file(&self, id: FileId) -> Result<Option<StoredBlob>, StoreError> {
        let mut files = self.files.files.iter();
        let Some(file) = files.find(|file| file.attachment.id == id) else {
            return Ok(None);
        };
        let mut messages = self.messages.iter();
        let message = messages.find(|message| message.id == file.message);
        Ok(message.map(|message| StoredBlob {
            message: file.message,
            channel: message.channel_id,
            file: file.blob.clone(),
            thumbnail: file.thumbnail.clone(),
        }))
    }
}

fn attachment_of(id: FileId, upload: &PendingUpload) -> Attachment {
    Attachment {
        id,
        name: upload.spec.name.clone(),
        size: upload.spec.size,
        kind: upload.spec.content.kind(),
    }
}

impl AttachmentWriter for MemoryStore {
    fn attach(&mut self, message: MessageId, uploads: &[UploadId]) -> Result<(), StoreError> {
        for id in uploads {
            let upload = self.upload(*id)?.ok_or_else(|| corrupt("unknown upload"))?;
            let blob = upload
                .file
                .clone()
                .ok_or_else(|| corrupt("upload not ready"))?;
            let file = FileId::new(self.files.last_file + 1).map_err(corrupt)?;
            self.files.last_file = file.get();
            self.files.files.push(StoredFile {
                message,
                attachment: attachment_of(file, &upload),
                blob,
                thumbnail: match upload.spec.content {
                    UploadContent::File
                    | UploadContent::Avatar { .. }
                    | UploadContent::Background { .. } => None,
                    UploadContent::Image { .. } => upload.thumbnail.clone(),
                },
            });
            self.files.uploads.retain(|pending| pending.id != *id);
        }
        Ok(())
    }

    fn attach_gif(&mut self, message: MessageId, gif: &StoredGif) -> Result<Contents, StoreError> {
        let entry = &gif.entry;
        let known = |hash: &BlobHash| self.files.blobs.contains_key(hash);
        let present = known(&entry.file) && known(&entry.thumbnail);
        if !present || !self.is_live_gif(&entry.file) {
            return Ok(Contents::Gone);
        }
        let file = FileId::new(self.files.last_file + 1).map_err(corrupt)?;
        self.files.last_file = file.get();
        self.files.files.push(StoredFile {
            message,
            attachment: Attachment {
                id: file,
                name: gif.name.clone(),
                size: entry.size,
                kind: disvoice_protocol::FileKind::Image {
                    format: disvoice_protocol::ImageFormat::Gif,
                    width: entry.width,
                    height: entry.height,
                },
            },
            blob: entry.file.clone(),
            thumbnail: Some(entry.thumbnail.clone()),
        });
        Ok(Contents::Present)
    }

    fn detach(&mut self, message: MessageId, files: &[FileId]) -> Result<(), StoreError> {
        self.files
            .files
            .retain(|file| file.message != message || !files.contains(&file.attachment.id));
        Ok(())
    }
}

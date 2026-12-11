//! Files attached to the draft of a channel (F234, F235): at most 5, not
//! empty, not above the server's maximum size, not twice the same, and only
//! where I may send files (F236). Pure logic.
//!
//! These checks only spare a useless upload and say why at once: the
//! server checks the same limits and the right again on every upload
//! (F233) and remains the only judge.

use disvoice_protocol::{
    FileLimits, FileName, FilePolicy, FileSize, MAX_ATTACHMENTS, MaxFileSize, Role, UploadContent,
};

use crate::files::attach::{Body, Loaded, SourceKey};
use crate::files::encode::Conversion;
use crate::files::name::with_extension;
use crate::files::picture::{ImageRefusal, Preview};

/// Identifier of a file attached to a draft, local to the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DraftFileId(u64);

impl DraftFileId {
    /// Identifier following this one (a `u64` is never exhausted by
    /// files attached by hand).
    pub(crate) fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

impl Default for DraftFileId {
    fn default() -> Self {
        Self(1)
    }
}

/// Why a file is not attached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AttachRefusal {
    /// The message already has 5 files (F234).
    TooMany,
    /// Larger than the server's maximum (F234).
    TooLarge(MaxFileSize),
    /// Empty file (F234).
    Empty,
    /// This file is already attached.
    Duplicate,
    /// I may not send files in this channel (F236).
    NotAllowed,
    /// A message being edited loses files, never gains one (F238).
    WhileEditing,
    /// The file could not be read, with its name (the system's reason
    /// goes to the log).
    Unreadable(String),
    /// Readable image that cannot be prepared, with its name: never sent
    /// with its metadata (F239).
    Image(String, ImageRefusal),
}

/// Why a preparation gave no file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unprepared {
    /// The system could not read it.
    Unreadable,
    /// Empty file.
    Empty,
    /// Above what the protocol describes.
    Oversized,
    /// Readable image that cannot be prepared.
    Image(ImageRefusal),
}

/// Where an attached file stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DraftFileStatus {
    /// Being read and prepared, outside the interface task; its path, if
    /// it has one.
    Preparing(Option<SourceKey>),
    /// Ready to be sent.
    Ready(ReadyFile),
}

/// Attached file ready to be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReadyFile {
    pub(crate) body: Body,
    /// Image: what is announced and its thumbnail.
    pub(crate) preview: Option<Preview>,
    key: SourceKey,
}

impl ReadyFile {
    /// Size of what is sent.
    pub(crate) fn size(&self) -> FileSize {
        self.body.size()
    }

    /// Content announced by `begin_upload`.
    pub(crate) fn content(&self) -> UploadContent {
        self.preview
            .as_ref()
            .map_or(UploadContent::File, Preview::content)
    }
}

/// File attached to a draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DraftFile {
    pub(crate) id: DraftFileId,
    pub(crate) name: FileName,
    pub(crate) status: DraftFileStatus,
}

impl DraftFile {
    /// Bytes to send: 0 until prepared.
    pub(crate) fn size(&self) -> u64 {
        match &self.status {
            DraftFileStatus::Preparing(_) => 0,
            DraftFileStatus::Ready(ready) => ready.size().get(),
        }
    }

    fn key(&self) -> Option<&SourceKey> {
        match &self.status {
            DraftFileStatus::Preparing(key) => key.as_ref(),
            DraftFileStatus::Ready(ready) => Some(&ready.key),
        }
    }
}

/// Files attached to the draft of one channel, in the order they were
/// attached.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DraftFiles {
    files: Vec<DraftFile>,
}

/// May someone of this role send files where this policy applies (F236)?
/// The server answers the same question on every upload and stays the
/// judge; the client only uses it to show or hide "Attach".
pub(crate) fn may_attach(policy: FilePolicy, role: Role) -> bool {
    match policy {
        FilePolicy::Everyone => true,
        FilePolicy::Admins => role == Role::Admin,
        FilePolicy::Nobody => false,
    }
}

impl DraftFiles {
    /// Adds a file being prepared, if it may be attached: `policy` is the
    /// channel's (`None`: unknown channel), `role` mine, `key` its path, if
    /// any.
    pub(crate) fn begin(
        &mut self,
        id: DraftFileId,
        name: FileName,
        key: Option<SourceKey>,
        (policy, role): (Option<FilePolicy>, Role),
    ) -> Result<(), AttachRefusal> {
        if !policy.is_some_and(|policy| may_attach(policy, role)) {
            return Err(AttachRefusal::NotAllowed);
        }
        if self.files.len() >= MAX_ATTACHMENTS {
            return Err(AttachRefusal::TooMany);
        }
        if key.as_ref().is_some_and(|key| self.holds(key, id)) {
            return Err(AttachRefusal::Duplicate);
        }
        self.files.push(DraftFile {
            id,
            name,
            status: DraftFileStatus::Preparing(key),
        });
        Ok(())
    }

    /// Outcome of a preparation: the file becomes ready, or leaves the
    /// draft with the reason. A file removed in the meantime is forgotten.
    pub(crate) fn finish(
        &mut self,
        id: DraftFileId,
        loaded: Result<Loaded, Unprepared>,
        limits: FileLimits,
    ) -> Result<(), AttachRefusal> {
        let Some(index) = self.files.iter().position(|file| file.id == id) else {
            return Ok(());
        };
        let name = self.files[index].name.to_string();
        let max = limits.max_file_bytes;
        let ready = loaded
            .map_err(|unprepared| refusal(unprepared, name, max))
            .and_then(|loaded| self.check(id, loaded, max));
        match ready {
            Ok((ready, conversion)) => {
                let file = &mut self.files[index];
                if conversion == Conversion::ToJpeg {
                    file.name = with_extension(&file.name, "jpg");
                }
                file.status = DraftFileStatus::Ready(ready);
                Ok(())
            }
            Err(refusal) => {
                self.files.remove(index);
                Err(refusal)
            }
        }
    }

    fn check(
        &self,
        id: DraftFileId,
        loaded: Loaded,
        max: MaxFileSize,
    ) -> Result<(ReadyFile, Conversion), AttachRefusal> {
        if loaded.body.size().get() > max.get() {
            return Err(AttachRefusal::TooLarge(max));
        }
        if self.holds(&loaded.key, id) {
            return Err(AttachRefusal::Duplicate);
        }
        let ready = ReadyFile {
            body: loaded.body,
            preview: loaded.preview,
            key: loaded.key,
        };
        Ok((ready, loaded.conversion))
    }

    /// Does another file than `id` come from `key`?
    fn holds(&self, key: &SourceKey, id: DraftFileId) -> bool {
        self.files
            .iter()
            .any(|file| file.id != id && file.key() == Some(key))
    }

    /// Takes a file out of the draft; `false` if it was not there.
    pub(crate) fn remove(&mut self, id: DraftFileId) -> bool {
        let before = self.files.len();
        self.files.retain(|file| file.id != id);
        self.files.len() != before
    }

    /// Attached files, in order.
    pub(crate) fn files(&self) -> &[DraftFile] {
        &self.files
    }

    /// Takes every file out for a send, if they are all ready; `None`
    /// while one is still being prepared (the draft is left as it is).
    pub(crate) fn take_ready(&mut self) -> Option<Vec<DraftFile>> {
        let ready = self
            .files
            .iter()
            .all(|file| matches!(file.status, DraftFileStatus::Ready(_)));
        ready.then(|| std::mem::take(&mut self.files))
    }

    /// Files of a send that did not go through come back first, before
    /// those attached since; beyond 5, the last ones attached leave the
    /// draft. Returns how many left.
    pub(crate) fn restore(&mut self, files: Vec<DraftFile>) -> usize {
        let since = std::mem::replace(&mut self.files, files);
        for file in since {
            let duplicate = file.key().is_some_and(|key| self.holds(key, file.id));
            if !duplicate {
                self.files.push(file);
            }
        }
        let extra = self.files.len().saturating_sub(MAX_ATTACHMENTS);
        self.files.truncate(MAX_ATTACHMENTS);
        extra
    }
}

fn refusal(unprepared: Unprepared, name: String, max: MaxFileSize) -> AttachRefusal {
    match unprepared {
        Unprepared::Unreadable => AttachRefusal::Unreadable(name),
        Unprepared::Empty => AttachRefusal::Empty,
        Unprepared::Oversized => AttachRefusal::TooLarge(max),
        Unprepared::Image(refusal) => AttachRefusal::Image(name, refusal),
    }
}

#[cfg(test)]
#[path = "draft_files_tests.rs"]
mod tests;

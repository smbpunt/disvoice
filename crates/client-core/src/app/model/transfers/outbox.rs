//! Messages with files being sent (F237): each send keeps the text, the
//! reply strip and the files of its draft, so that a failure or
//! "Cancel" gives them all back; its files go through
//! "asked" (`begin_upload`), "sending" (bytes counted) and "sent"; once
//! they are all sent, the message is posted. Pure logic.

use disvoice_protocol::{MessageBody, UploadId};

use crate::app::composer::ReplyTarget;
use crate::app::model::attach::Place;
use crate::state::draft_files::DraftFile;

/// Identifier of a send, local to the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SendId(u64);

/// Where a file of a send stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileStage {
    /// `begin_upload` sent, its `upload_ready` awaited.
    Asked,
    /// Bytes being sent to this upload.
    Sending { upload: UploadId, sent: u64 },
    /// Received whole by the server.
    Sent(UploadId),
}

impl FileStage {
    fn upload(self) -> Option<UploadId> {
        match self {
            Self::Asked => None,
            Self::Sending { upload, .. } | Self::Sent(upload) => Some(upload),
        }
    }
}

/// Where a send stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SendStage {
    /// Files being sent: "Cancel" still possible.
    Uploading,
    /// All files received, `send_message` sent: too late to cancel.
    Posting,
}

/// A file of a send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OutgoingFile {
    /// The file as it was in the draft, to give back.
    pub(crate) draft: DraftFile,
    pub(crate) stage: FileStage,
}

/// A message with files being sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Send {
    pub(crate) id: SendId,
    pub(crate) place: Place,
    /// Text; `None` for files alone.
    pub(crate) body: Option<MessageBody>,
    /// Message it replies to (F211).
    pub(crate) reply: Option<ReplyTarget>,
    pub(crate) files: Vec<OutgoingFile>,
    pub(crate) stage: SendStage,
}

impl Send {
    /// Uploads already granted by the server, to cancel.
    pub(crate) fn uploads(&self) -> Vec<UploadId> {
        self.files
            .iter()
            .filter_map(|file| file.stage.upload())
            .collect()
    }
}

/// Sends in progress, every channel together.
#[derive(Debug, Clone, Default)]
pub(crate) struct Outbox {
    sends: Vec<Send>,
    next: u64,
}

impl Outbox {
    /// A send identifier no send of the outbox uses: an import of GIFs
    /// (F251) runs its uploads under it.
    pub(crate) fn reserve(&mut self) -> SendId {
        self.next += 1;
        SendId(self.next)
    }

    /// A new send of these files; its identifier.
    pub(crate) fn start(
        &mut self,
        place: Place,
        body: Option<MessageBody>,
        reply: Option<ReplyTarget>,
        files: Vec<DraftFile>,
    ) -> SendId {
        self.next += 1;
        let id = SendId(self.next);
        let files = files
            .into_iter()
            .map(|draft| OutgoingFile {
                draft,
                stage: FileStage::Asked,
            })
            .collect();
        self.sends.push(Send {
            id,
            place,
            body,
            reply,
            files,
            stage: SendStage::Uploading,
        });
        id
    }

    /// The server granted an upload to file `index`; `false` if the send
    /// is no longer there (cancelled meanwhile: the upload is to cancel).
    pub(crate) fn begun(&mut self, id: SendId, index: usize, upload: UploadId) -> bool {
        match self.file_mut(id, index) {
            Some(file) => {
                file.stage = FileStage::Sending { upload, sent: 0 };
                true
            }
            None => false,
        }
    }

    /// Bytes of file `index` sent so far.
    pub(crate) fn progressed(&mut self, id: SendId, index: usize, bytes: u64) {
        if let Some(file) = self.file_mut(id, index)
            && let FileStage::Sending { sent, .. } = &mut file.stage
        {
            *sent = bytes;
        }
    }

    /// File `index` received whole; when it is the last one, the send
    /// is posting and its uploads come back, in the order of the files.
    pub(crate) fn sent(&mut self, id: SendId, index: usize) -> Option<Vec<UploadId>> {
        let file = self.file_mut(id, index)?;
        if let FileStage::Sending { upload, .. } = file.stage {
            file.stage = FileStage::Sent(upload);
        }
        let send = self.sends.iter_mut().find(|send| send.id == id)?;
        let uploads: Option<Vec<UploadId>> = send
            .files
            .iter()
            .map(|file| match file.stage {
                FileStage::Sent(upload) => Some(upload),
                FileStage::Asked | FileStage::Sending { .. } => None,
            })
            .collect();
        if uploads.is_some() {
            send.stage = SendStage::Posting;
        }
        uploads
    }

    /// The send leaves the outbox: posted, failed or cancelled.
    pub(crate) fn take(&mut self, id: SendId) -> Option<Send> {
        let index = self.sends.iter().position(|send| send.id == id)?;
        Some(self.sends.remove(index))
    }

    /// Takes the send `id` if it can still be cancelled.
    pub(crate) fn cancel(&mut self, id: SendId) -> Option<Send> {
        let cancellable = self
            .sends
            .iter()
            .any(|send| send.id == id && send.stage == SendStage::Uploading);
        cancellable.then(|| self.take(id)).flatten()
    }

    /// Sends of this channel, oldest first.
    pub(crate) fn of(&self, place: Place) -> impl Iterator<Item = &Send> {
        self.sends.iter().filter(move |send| send.place == place)
    }

    /// Every send, oldest first.
    pub(crate) fn all(&self) -> &[Send] {
        &self.sends
    }

    /// Takes out the sends `keep` refuses (those of a server removed).
    pub(crate) fn drain(&mut self, keep: impl Fn(&Send) -> bool) -> Vec<Send> {
        let (kept, gone) = std::mem::take(&mut self.sends)
            .into_iter()
            .partition(|send| keep(send));
        self.sends = kept;
        gone
    }

    fn file_mut(&mut self, id: SendId, index: usize) -> Option<&mut OutgoingFile> {
        self.sends
            .iter_mut()
            .find(|send| send.id == id)?
            .files
            .get_mut(index)
    }
}

//! Files of the messages in the model (F236 to F238, F243): sends with
//! their outbox, the files of the message being edited, downloads, the
//! "Files" setting of a channel; and here, what the engine's transfers
//! tell the model: an upload granted, sent or failed, a download finished
//! or failed, and the bytes moved so far.

use disvoice_protocol::{FileId, UploadId};

pub(crate) mod channel_files;
pub(crate) mod downloads;
pub(crate) mod edit_files;
pub(crate) mod outbox;
pub(crate) mod sending;

use super::AppModel;
use crate::app::command::{Command, Purpose};
use crate::app::states::ServerStates;
use crate::files::transfer::Saved;
use crate::i18n::TransferWhy;
use crate::servers::{RequestError, ServerId};
use outbox::SendId;

/// Outcome of a step of a transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TransferEvent {
    /// The server granted an upload to file `index` of a send.
    Begun {
        server: ServerId,
        send: SendId,
        index: usize,
        upload: UploadId,
    },
    /// File `index` of a send (and its thumbnail) received whole.
    Sent { send: SendId, index: usize },
    /// File `index` of a send not sent.
    UploadFailed {
        send: SendId,
        index: usize,
        why: TransferWhy,
    },
    /// A download is written.
    Downloaded {
        server: ServerId,
        file: FileId,
        saved: Saved,
    },
    /// A download failed; nothing is left of it.
    DownloadFailed {
        server: ServerId,
        file: FileId,
        why: TransferWhy,
    },
}

/// A transfer whose bytes are counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum TransferKey {
    /// File `index` of a send.
    Upload(SendId, usize),
    /// Download of a file of a server.
    Download(ServerId, FileId),
}

/// State of the files of the messages.
#[derive(Debug, Clone, Default)]
pub(crate) struct FilesState {
    /// Messages with files being sent (F237).
    pub(crate) outbox: outbox::Outbox,
    /// Files of the message being edited (F238).
    pub(crate) edit: edit_files::EditFiles,
    /// Downloads of this launch (F243).
    pub(crate) downloads: downloads::Downloads,
    /// The system's Downloads folder, if found (F243).
    pub(crate) system_downloads: Option<std::path::PathBuf>,
}

impl AppModel {
    /// A step of a transfer.
    pub(crate) fn transfer_event(
        &mut self,
        event: TransferEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match event {
            TransferEvent::Begun {
                server,
                send,
                index,
                upload,
            } => self.upload_begun(server, send, index, upload),
            TransferEvent::Sent { send, index } => self.upload_sent(send, index, states),
            TransferEvent::UploadFailed { send, index, why } => {
                self.upload_failed(send, index, why)
            }
            TransferEvent::Downloaded {
                server,
                file,
                saved,
            } => {
                self.files.downloads.done(server, file, saved);
                Vec::new()
            }
            TransferEvent::DownloadFailed { server, file, why } => {
                self.download_failed(server, file, why);
                Vec::new()
            }
        }
    }

    /// A request about files failed: said where it belongs.
    pub(crate) fn files_request_failed(&mut self, purpose: &Purpose, error: &RequestError) {
        match purpose {
            Purpose::RemoveFiles { last } => self.removal_failed(*last, error),
            Purpose::ChannelFiles => self.channel_files_failed(error),
            Purpose::CancelUpload => tracing::debug!("upload not cancelled: {error}"),
            // Passed through `files_posted`; no other purpose comes here.
            Purpose::SendFiles(_)
            | Purpose::Share(_)
            | Purpose::Speaking
            | Purpose::Jump(..)
            | Purpose::Pin(_)
            | Purpose::Pins(..)
            | Purpose::Search(_)
            | Purpose::Admin(_)
            | Purpose::Token
            | Purpose::React
            | Purpose::Reactors(..)
            | Purpose::Reply(_)
            | Purpose::Send(_)
            | Purpose::Edit
            | Purpose::Delete
            | Purpose::History(_) => {}
        }
    }

    /// Bytes moved so far by the running transfers.
    pub(crate) fn transfers_progressed(&mut self, moved: &[(TransferKey, u64)]) {
        for (key, bytes) in moved {
            match *key {
                TransferKey::Upload(send, index) => {
                    self.files.outbox.progressed(send, index, *bytes)
                }
                TransferKey::Download(server, file) => {
                    self.files.downloads.progressed(server, file, *bytes);
                }
            }
        }
    }
}

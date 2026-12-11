//! Files of the messages (F234 to F238, F243): attached to the draft of
//! the displayed channel, sent, removed from a message being edited,
//! downloaded.

use std::path::PathBuf;

use disvoice_protocol::FileId;

pub use crate::app::model::transfers::outbox::SendId;
pub use crate::files::attach::Attachable;
pub use crate::state::draft_files::DraftFileId;

/// User action on the files of the messages.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FilesIntent {
    /// "Attach", a drop on the chat or a paste: these files join the
    /// draft of the displayed channel, prepared outside the interface task.
    Attach(Vec<Attachable>),
    /// Button removing this file from the draft.
    Remove(DraftFileId),
    /// "Cancel" of a send in progress: its text and files come back into
    /// the composer (F237).
    CancelSend(SendId),
    /// Removes this file from the message being edited (F238); sent with
    /// the edit.
    RemoveFromMessage(FileId),
    /// Downloads this file of a message of the displayed channel into the
    /// download folder (F243).
    Download(FileId),
    /// Stops this download of the displayed server; its partial file is
    /// removed (F243).
    CancelDownload(FileId),
    /// Download folder chosen in the settings (F243); `None`: the
    /// system's Downloads folder.
    SetDownloadFolder(Option<PathBuf>),
}

//! Files around the composer (F235 to F238) and downloads (F243): the
//! "Attach" button where I may send files, the files of the draft, the
//! sends in progress with their bar and "Cancel", the files of the
//! message being edited with "Remove", and the files of the messages
//! with the state of their download.

use disvoice_protocol::{Attachment, FileId, MessageId};

use super::super::model::AppModel;
use super::super::model::attach::Place;
use super::super::model::transfers::downloads::DownloadState;
use super::super::model::transfers::outbox::{FileStage, Send, SendId, SendStage};
use super::DraftFileView;
use crate::i18n::{FilesLabel, Lang, TransferLabel, downloaded, file_progress, file_size};
use crate::state::ServerState;
use crate::state::draft_files::may_attach;

/// Files around the composer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ComposerFilesView {
    /// "Attach" (opens the file picker; drop and paste also attach), only
    /// where I may send files, outside an edit and online (F236).
    pub attach: Option<String>,
    /// Files attached to the draft (F235).
    pub draft: Vec<DraftFileView>,
    /// Messages with files being sent from this channel (F237).
    pub sending: Vec<OutgoingView>,
    /// Files of the message being edited, each removable (F238).
    pub editing: Vec<EditFileView>,
}

/// A message with files being sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutgoingView {
    /// For "Cancel" (`FilesIntent::CancelSend`).
    pub id: SendId,
    /// Its files, each with its bar.
    pub files: Vec<OutgoingFileView>,
    /// "Cancel" while files are being sent; absent once the message is
    /// posted.
    pub cancel: Option<String>,
}

/// A file being sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutgoingFileView {
    /// Its name.
    pub name: String,
    /// "Waiting…", "1.2 MB / 3.4 MB", "Sent".
    pub detail: String,
    /// Share sent, 0 to 1000 (‰), for the bar.
    pub permille: u16,
}

/// A file of the message being edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditFileView {
    /// For "Remove" (`FilesIntent::RemoveFromMessage`).
    pub id: FileId,
    /// Its name and size.
    pub name: String,
    /// Label of the remove button.
    pub remove: String,
}

/// A file of a loaded message, for its card (F243; drawn by T83).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageFileView {
    /// Message it belongs to.
    pub message: MessageId,
    /// The file, for `FilesIntent::Download`.
    pub file: FileId,
    /// Name given by the sender (shown, never used as a path here).
    pub name: String,
    /// Its size.
    pub size: String,
    /// Its download of this launch, if any.
    pub download: Option<DownloadView>,
}

/// A download of this launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadView {
    /// "1.2 MB / 3.4 MB", "Downloaded: notes (1).pdf", or "Download"
    /// again after a failure.
    pub detail: String,
    /// Share received, 0 to 1000 (‰); 1000 once written.
    pub permille: u16,
    /// Being downloaded: "Download" is not offered.
    pub running: bool,
}

/// Files around the composer of the channel `place`.
pub(super) fn composer_files(
    model: &AppModel,
    online: bool,
    state: &ServerState,
    place: Place,
) -> ComposerFilesView {
    let lang = model.lang();
    let editing = model.composer.editing();
    let allowed = state
        .channel_files(place.1)
        .is_some_and(|policy| may_attach(policy, state.role()));
    let attach = (online && allowed && editing.is_none())
        .then(|| TransferLabel::Attach.text(lang).to_owned());
    ComposerFilesView {
        attach,
        draft: super::draft_files::draft_files(model, place),
        sending: model
            .files
            .outbox
            .of(place)
            .map(|send| sending(send, lang))
            .collect(),
        editing: model
            .files
            .edit
            .kept(editing)
            .into_iter()
            .map(|file| edit_file(file, lang))
            .collect(),
    }
}

fn sending(send: &Send, lang: Lang) -> OutgoingView {
    let posting = send.stage == SendStage::Posting;
    let files = send
        .files
        .iter()
        .map(|file| {
            let total = file.draft.size();
            let (detail, sent) = match file.stage {
                FileStage::Asked => (TransferLabel::Waiting.text(lang).to_owned(), 0),
                FileStage::Sending { sent, .. } => (file_progress(sent, total, lang), sent),
                FileStage::Sent(_) if posting => {
                    (TransferLabel::Posting.text(lang).to_owned(), total)
                }
                FileStage::Sent(_) => (TransferLabel::Sent.text(lang).to_owned(), total),
            };
            OutgoingFileView {
                name: file.draft.name.as_str().to_owned(),
                detail,
                permille: permille(sent, total),
            }
        })
        .collect();
    let cancel = match send.stage {
        SendStage::Uploading => Some(TransferLabel::Cancel.text(lang).to_owned()),
        SendStage::Posting => None,
    };
    OutgoingView {
        id: send.id,
        files,
        cancel,
    }
}

fn edit_file(file: &Attachment, lang: Lang) -> EditFileView {
    EditFileView {
        id: file.id,
        name: format!("{} ({})", file.name, file_size(file.size.get(), lang)),
        remove: FilesLabel::Remove.text(lang).to_owned(),
    }
}

/// Files of the loaded messages of the channel `place`, oldest first.
pub(super) fn message_files(
    model: &AppModel,
    state: &ServerState,
    (server, channel): Place,
) -> Vec<MessageFileView> {
    let lang = model.lang();
    state
        .messages(channel)
        .into_iter()
        .flat_map(|message| {
            message
                .content
                .attachments()
                .iter()
                .map(move |file| (message.id, file))
        })
        .map(|(message, file)| MessageFileView {
            message,
            file: file.id,
            name: file.name.to_string(),
            size: file_size(file.size.get(), lang),
            download: model
                .files
                .downloads
                .of(server, file.id)
                .map(|state| download(state, lang)),
        })
        .collect()
}

fn download(state: &DownloadState, lang: Lang) -> DownloadView {
    let (detail, permille_done, running) = match state {
        DownloadState::Running {
            received, total, ..
        } => (
            file_progress(*received, *total, lang),
            permille(*received, *total),
            true,
        ),
        DownloadState::Done(saved) => (downloaded(&saved.name, lang), 1000, false),
        DownloadState::Failed => (TransferLabel::Download.text(lang).to_owned(), 0, false),
    };
    DownloadView {
        detail,
        permille: permille_done,
        running,
    }
}

/// Share `done / total` in thousandths, 1000 for an empty file.
fn permille(done: u64, total: u64) -> u16 {
    if total == 0 {
        return 1000;
    }
    let share = u128::from(done.min(total)) * 1000 / u128::from(total);
    u16::try_from(share).unwrap_or(1000)
}

#[cfg(test)]
mod tests {
    use super::permille;

    #[test]
    fn the_bar_stays_between_zero_and_one_thousand() {
        assert_eq!(permille(0, 10), 0);
        assert_eq!(permille(5, 10), 500);
        assert_eq!(permille(20, 10), 1000);
        assert_eq!(permille(0, 0), 1000);
        assert_eq!(permille(u64::MAX, u64::MAX), 1000);
    }
}

//! Files of the message being edited (F238): shown above the composer,
//! each with "Remove"; the removals leave with the edit
//! (`edit_message.remove_attachments`). Removing a file is possible,
//! adding one is not. The server refuses to remove the last file of a
//! message without text: its refusal is said in words.

use disvoice_protocol::{
    Attachment, ClientMessage, ErrorCode, FileId, FileIds, MessageBody, MessageId,
};

use crate::app::command::{Command, Purpose};
use crate::app::composer::FilesDraft;
use crate::app::model::AppModel;
use crate::i18n::{ChatText, ConnectionText, TransferText, Translated};
use crate::servers::{RequestError, ServerId};

/// Files of the message being edited, and those removed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct EditFiles {
    /// Message they belong to: the files count only while it is edited.
    message: Option<MessageId>,
    files: Vec<Attachment>,
    removed: Vec<FileId>,
}

impl EditFiles {
    /// Files still in the message being edited.
    pub(crate) fn kept(&self, editing: Option<MessageId>) -> Vec<&Attachment> {
        if editing.is_none() || editing != self.message {
            return Vec::new();
        }
        self.files
            .iter()
            .filter(|file| !self.removed.contains(&file.id))
            .collect()
    }

    /// Files removed from `editing`, if it is the message being edited.
    fn removed(&self, editing: MessageId) -> &[FileId] {
        if self.message == Some(editing) {
            &self.removed
        } else {
            &[]
        }
    }

    fn has_files(&self, editing: MessageId) -> bool {
        self.message == Some(editing) && !self.files.is_empty()
    }
}

impl AppModel {
    /// Editing starts: the files of the message come with its text.
    pub(crate) fn edit_files_start(&mut self, message: MessageId, files: &[Attachment]) {
        self.files.edit = EditFiles {
            message: Some(message),
            files: files.to_vec(),
            removed: Vec::new(),
        };
    }

    /// "Remove" on a file of the message being edited.
    pub(crate) fn remove_from_message(&mut self, file: FileId) {
        let editing = self.composer.editing();
        let known = self
            .files
            .edit
            .kept(editing)
            .iter()
            .any(|kept| kept.id == file);
        if known {
            self.files.edit.removed.push(file);
        }
    }

    /// Enter during the edit of a message with files: the text may be
    /// empty, the removals leave with it. `None`: an ordinary edit.
    pub(crate) fn send_edit_with_files(&mut self, server: ServerId) -> Option<Vec<Command>> {
        let editing = self.composer.editing()?;
        let removed = self.files.edit.removed(editing).to_vec();
        let empty = self.composer.draft().text().trim().is_empty();
        if removed.is_empty() && !(empty && self.files.edit.has_files(editing)) {
            return None;
        }
        let Some(FilesDraft::Edit(message_id, body)) =
            self.composer.take_with_files(&mut self.revisions)
        else {
            return Some(Vec::new());
        };
        let last = body.is_none() && removed.len() == self.files.edit.files.len();
        self.files.edit = EditFiles::default();
        Some(edit_request(server, message_id, body, removed, last))
    }

    /// An edit removing files was refused: "last file" only when it left
    /// the message without text nor file.
    pub(crate) fn removal_failed(&mut self, last: bool, error: &RequestError) {
        if last && *error == RequestError::Rejected(ErrorCode::InvalidState) {
            self.notice = Some(Translated::new(|lang| TransferText::LastFile.text(lang)));
            return;
        }
        let (error, zone) = (error.clone(), self.zone);
        self.notice = Some(Translated::new(move |lang| {
            let reason = ConnectionText::Request(error.clone(), zone).text(lang);
            ChatText::EditFailed(reason).text(lang)
        }));
    }
}

fn edit_request(
    server: ServerId,
    message_id: MessageId,
    body: Option<MessageBody>,
    removed: Vec<FileId>,
    last: bool,
) -> Vec<Command> {
    let purpose = if removed.is_empty() {
        Purpose::Edit
    } else {
        Purpose::RemoveFiles { last }
    };
    let Ok(remove_attachments) = FileIds::new(removed) else {
        return Vec::new();
    };
    vec![Command::Request {
        server,
        message: ClientMessage::EditMessage {
            message_id,
            body,
            remove_attachments,
        },
        purpose,
    }]
}

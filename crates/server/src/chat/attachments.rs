//! Files of the messages (F30, F233, F238, F245): uploads that become the
//! files of a sent message, files removed by an edit, and the text a search
//! sees of a message.

use disvoice_protocol::{
    ChannelId, ChatMessage, FileId, MessageBody, MessageContent, MessageId, Timestamp, UploadId,
};

use super::store::ChatError;
use crate::files::{FileReader, UploadReader, UploadUse, ready_upload};
use crate::rights::{self, ChannelPolicy, SessionKey, Viewer};
use crate::storage::StoreError;

/// Writing of the files of the messages.
pub(crate) trait AttachmentWriter {
    /// Turns these uploads into the files of message `message`, in this
    /// order; the uploads disappear, their contents stay.
    fn attach(&mut self, message: MessageId, uploads: &[UploadId]) -> Result<(), StoreError>;
    /// Removes these files from message `message`.
    fn detach(&mut self, message: MessageId, files: &[FileId]) -> Result<(), StoreError>;
}

/// Uploads attached by `send_message`, with the session that sends them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Uploads {
    /// Session of the sender: only its uploads can be attached.
    pub(crate) session: SessionKey,
    /// Uploads, in the order of the message.
    pub(crate) ids: Vec<UploadId>,
    /// Instant of the sending: an upload whose 10 minutes are over is
    /// unknown (F233).
    pub(crate) now: Timestamp,
}

/// Change made by `edit_message` (F33, F238).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MessageChange {
    /// New text; `None` to keep only the files.
    pub(crate) body: Option<MessageBody>,
    /// Files to remove.
    pub(crate) remove: Vec<FileId>,
}

#[cfg(test)]
impl MessageChange {
    /// New text, files unchanged.
    pub(crate) fn text(body: MessageBody) -> Self {
        Self {
            body: Some(body),
            remove: Vec::new(),
        }
    }
}

/// Before sending: the file setting of the channel is read again for the
/// sender (F236), and each upload must be complete, of this session and of
/// this channel (F233).
pub(super) fn check_uploads<S: FileReader + UploadReader>(
    store: &S,
    viewer: Viewer,
    (channel, policy): (ChannelId, ChannelPolicy),
    uploads: &Uploads,
) -> Result<(), ChatError> {
    let files = store.file_policy(channel)?.ok_or(ChatError::NotFound)?;
    rights::authorize_files(viewer, channel, policy, files)?;
    for id in &uploads.ids {
        match ready_upload(store, (uploads.session, uploads.now), channel, *id)? {
            Ok(_) => {}
            Err(UploadUse::Unknown) => return Err(ChatError::UnknownUpload),
            Err(UploadUse::Incomplete) => return Err(ChatError::UploadIncomplete),
        }
    }
    Ok(())
}

/// An edit only removes files of this message (`not_found` otherwise), and
/// never leaves it without text nor file (F238, `invalid_state`).
pub(super) fn check_change(message: &ChatMessage, change: &MessageChange) -> Result<(), ChatError> {
    let files = message.content.attachments();
    let foreign = |id: &FileId| !files.iter().any(|file| file.id == *id);
    if change.remove.iter().any(foreign) {
        return Err(ChatError::NotFound);
    }
    if change.body.is_none() && files.len() <= change.remove.len() {
        return Err(ChatError::InvalidState);
    }
    Ok(())
}

/// Text of a message as the search sees it (F245): its text followed by the
/// names of its files.
pub(crate) fn searchable_text(content: &MessageContent) -> String {
    let names = content.attachments().iter().map(|file| file.name.as_str());
    let body = content.body().map(MessageBody::as_str);
    body.into_iter().chain(names).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{
        Attachment, FileKind, FileName, FileSize, MentionSet, Nickname, PinState, Timestamp, UserId,
    };

    use super::*;

    fn file(id: u64, name: &str) -> Attachment {
        Attachment {
            id: FileId::new(id).unwrap(),
            name: FileName::new(name).unwrap(),
            size: FileSize::new(3).unwrap(),
            kind: FileKind::File,
        }
    }

    fn message(body: Option<&str>, files: Vec<Attachment>) -> ChatMessage {
        ChatMessage {
            id: MessageId::new(1).unwrap(),
            channel_id: ChannelId::new(1).unwrap(),
            author_id: UserId::new(1).unwrap(),
            author_nickname: Nickname::new("alice").unwrap(),
            content: MessageContent::new(body.map(|text| MessageBody::new(text).unwrap()), files)
                .unwrap(),
            created_at: Timestamp(0),
            edited_at: None,
            mentions: MentionSet::none(),
            reply: None,
            pin: PinState::Unpinned,
        }
    }

    fn change(body: Option<&str>, remove: &[u64]) -> MessageChange {
        MessageChange {
            body: body.map(|text| MessageBody::new(text).unwrap()),
            remove: remove.iter().map(|id| FileId::new(*id).unwrap()).collect(),
        }
    }

    #[test]
    fn only_files_of_the_message_are_removed() {
        let sent = message(Some("x"), vec![file(1, "a.pdf"), file(2, "b.pdf")]);
        assert!(check_change(&sent, &change(Some("x"), &[2])).is_ok());
        let other = check_change(&sent, &change(Some("x"), &[3]));
        assert!(matches!(other, Err(ChatError::NotFound)));
    }

    /// F238: the last file of a message without text stays, unless a text
    /// is written.
    #[test]
    fn a_message_never_ends_without_text_nor_file() {
        let files_only = message(None, vec![file(1, "a.pdf"), file(2, "b.pdf")]);
        assert!(check_change(&files_only, &change(None, &[1])).is_ok());
        let last = check_change(&files_only, &change(None, &[1, 2]));
        assert!(matches!(last, Err(ChatError::InvalidState)));
        assert!(check_change(&files_only, &change(Some("texte"), &[1, 2])).is_ok());
        let text_only = message(Some("x"), Vec::new());
        let emptied = check_change(&text_only, &change(None, &[]));
        assert!(matches!(emptied, Err(ChatError::InvalidState)));
    }

    #[test]
    fn the_search_sees_the_text_then_the_file_names() {
        let sent = message(Some("voici"), vec![file(1, "capture-ecran.png")]);
        assert_eq!(searchable_text(&sent.content), "voici capture-ecran.png");
        let files_only = message(None, vec![file(1, "a.pdf"), file(2, "b.pdf")]);
        assert_eq!(searchable_text(&files_only.content), "a.pdf b.pdf");
    }
}

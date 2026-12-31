//! Files of the messages (F30, F233, F238, F245, F250): uploads, or a GIF
//! of the library, that become the files of a sent message, the GIFs they
//! bring into the library (F249), files removed by an edit, and the text a
//! search sees of a message.

use disvoice_protocol::{
    ChannelId, ChatMessage, FileId, FileName, MessageBody, MessageContent, MessageId, PreviewTitle,
    Timestamp, UploadId, UserId,
};

use super::store::ChatError;
use crate::files::{
    Destination, FileReader, UploadReader, UploadUse, Usage, UsageReader, check_stored,
    ready_upload,
};
use crate::gifs::{GifEntry, GifIntake, admit_all, entry_of_upload, gif_name, require_enabled};
use crate::rights::{self, ChannelPolicy, SessionKey, Viewer};
use crate::server_info::SettingsStore;
use crate::storage::StoreError;

/// Are the contents of a stored file still there?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Contents {
    /// They are, and the file is attached.
    Present,
    /// One of them is gone: nothing is attached.
    Gone,
}

/// Writing of the files of the messages.
pub(crate) trait AttachmentWriter {
    /// Turns these uploads into the files of message `message`, in this
    /// order; the uploads disappear, their contents stay.
    fn attach(&mut self, message: MessageId, uploads: &[UploadId]) -> Result<(), StoreError>;
    /// Makes a GIF of the library the file of message `message` (F250): an
    /// ordinary file, with its own identifier, that references its contents.
    /// `Gone` if the GIF left the library or its contents the disk.
    fn attach_gif(&mut self, message: MessageId, gif: &StoredGif) -> Result<Contents, StoreError>;
    /// Removes these files from message `message`.
    fn detach(&mut self, message: MessageId, files: &[FileId]) -> Result<(), StoreError>;
}

/// A GIF of the library sent by `send_gif` (F250).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredGif {
    /// Name of the file of the message.
    pub(crate) name: FileName,
    /// The GIF, its contents and its dimensions.
    pub(crate) entry: GifEntry,
}

/// Files of a message being sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MessageFiles {
    /// None: a text only.
    Nothing,
    /// Uploads of the sender (`send_message`).
    Uploads(Uploads),
    /// A GIF of the library (`send_gif`).
    Gif(StoredGif),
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

/// Before sending: a GIF of the library needs the library enabled (F252);
/// the file setting of the channel is read again for the sender (F236); each upload must be complete, of this session and of this
/// channel (F233); a GIF of the library counts in the quotas like any file
/// (F250, F259). Returns the GIFs among the files.
pub(super) fn check_files<S>(
    store: &S,
    (author, viewer): (UserId, Viewer),
    (channel, policy): (ChannelId, ChannelPolicy),
    files: &MessageFiles,
) -> Result<Vec<GifEntry>, ChatError>
where
    S: FileReader + UploadReader + UsageReader + SettingsStore,
{
    let may_send = |store: &S| -> Result<(), ChatError> {
        let setting = store.file_policy(channel)?.ok_or(ChatError::NotFound)?;
        Ok(rights::authorize_files(viewer, channel, policy, setting)?)
    };
    match files {
        MessageFiles::Nothing => Ok(Vec::new()),
        MessageFiles::Uploads(uploads) => {
            may_send(store)?;
            check_uploads(store, channel, uploads)
        }
        MessageFiles::Gif(gif) => {
            let settings = store.server_settings()?;
            require_enabled(settings.gif_library).map_err(ChatError::Library)?;
            may_send(store)?;
            let limits = settings.limits;
            let usage = Usage {
                server: store.server_usage()?,
                member: store.member_usage(author)?,
            };
            let bound = rights::bound_by_member_quota(viewer.powers);
            check_stored(gif.entry.size, bound, limits, usage).map_err(ChatError::Limit)?;
            Ok(vec![gif.entry.clone()])
        }
    }
}

/// Attaches the files to the stored message `id`, then brings its GIFs into
/// the library, or counts them as sent, if the channel feeds it (F249,
/// F250). A GIF of the library whose contents left meanwhile: `not_found`.
pub(super) fn attach_files<S>(
    store: &mut S,
    (id, policy): (MessageId, ChannelPolicy),
    files: &MessageFiles,
    gifs: &[GifEntry],
) -> Result<(), ChatError>
where
    S: AttachmentWriter + GifIntake + SettingsStore,
{
    match files {
        MessageFiles::Nothing => return Ok(()),
        MessageFiles::Uploads(uploads) => store.attach(id, &uploads.ids)?,
        MessageFiles::Gif(gif) => match store.attach_gif(id, gif)? {
            Contents::Present => {}
            Contents::Gone => return Err(ChatError::NotFound),
        },
    }
    let state = store.server_settings()?.gif_library;
    Ok(admit_all(store, (policy, state), gifs)?)
}

/// Each upload must be complete, of this session and of this channel; the
/// GIFs among them.
fn check_uploads<S: UploadReader>(
    store: &S,
    channel: ChannelId,
    uploads: &Uploads,
) -> Result<Vec<GifEntry>, ChatError> {
    let mut gifs: Vec<GifEntry> = Vec::new();
    for id in &uploads.ids {
        let caller = (uploads.session, uploads.now);
        let upload = match ready_upload(store, caller, Destination::Channel(channel), *id)? {
            Ok(upload) => upload,
            Err(UploadUse::Unknown) => return Err(ChatError::UnknownUpload),
            Err(UploadUse::Incomplete) => return Err(ChatError::UploadIncomplete),
        };
        let entry = gif_name(&upload.spec.name).and_then(|name| entry_of_upload(&upload, name));
        // A GIF counts once per message (F250).
        let new = entry.filter(|entry| !gifs.iter().any(|gif| gif.file == entry.file));
        gifs.extend(new);
    }
    Ok(gifs)
}

/// The note of a playback is never edited (F540, `invalid_state`). An edit
/// only removes files of this message (`not_found` otherwise), and never
/// leaves it without text nor file (F238, `invalid_state`).
pub(super) fn check_change(message: &ChatMessage, change: &MessageChange) -> Result<(), ChatError> {
    let files = match &message.content {
        MessageContent::Text(content) => content.attachments(),
        MessageContent::Playback(_) => return Err(ChatError::InvalidState),
    };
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
/// names of its files, or the title of the note of a playback (F540).
pub(crate) fn searchable_text(content: &MessageContent) -> String {
    let content = match content {
        MessageContent::Text(content) => content,
        MessageContent::Playback(note) => {
            let title = note.title().map(PreviewTitle::as_str);
            return title.unwrap_or_default().to_owned();
        }
    };
    let names = content.attachments().iter().map(|file| file.name.as_str());
    let body = content.body().map(MessageBody::as_str);
    body.into_iter().chain(names).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{
        Attachment, FileKind, FileName, FileSize, MentionSet, Nickname, PinState, TextContent,
        Timestamp, UserId,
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
            author_role: disvoice_protocol::RoleId::new(4).unwrap(),
            author_nickname: Nickname::new("alice").unwrap(),
            author_avatar: None,
            content: TextContent::new(body.map(|text| MessageBody::new(text).unwrap()), files)
                .unwrap()
                .into(),
            created_at: Timestamp(0),
            edited_at: None,
            mentions: MentionSet::none(),
            reply: None,
            pin: PinState::Unpinned,
            link_preview: None,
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

    /// F540: the note of a playback is found by its title, and by nothing
    /// else of it.
    #[test]
    fn the_search_sees_the_title_of_a_note() {
        use disvoice_protocol::{
            EntryNote, PlaybackMedia, PlaybackNote, PlaybackOutcome, PreviewTitle, VideoId,
        };
        let note = MessageContent::Playback(PlaybackNote::Entry(EntryNote {
            media: PlaybackMedia::Video,
            video_id: VideoId::new("dQw4w9WgXcQ").unwrap(),
            title: PreviewTitle::new("Un titre").unwrap(),
            outcome: PlaybackOutcome::Launched,
        }));
        assert_eq!(searchable_text(&note), "Un titre");
    }
}

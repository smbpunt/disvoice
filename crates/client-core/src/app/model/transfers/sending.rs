//! Enter with files attached (F237): the files leave the draft for the
//! outbox, each is asked (`begin_upload`) and sent outside the interface
//! task, then the message is posted with them. The composer stays free
//! for the next message. A failure or "Cancel" gives the text and the
//! files back to the draft of their channel, with the reason; the server
//! judges every limit and right.

use std::sync::Arc;

use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, FileRequest, MessageBody, MessageId, OutgoingContent,
    UploadContent, UploadId, UploadIds, UploadSpec, UploadTarget,
};

use super::outbox::{Send, SendId};
use crate::app::command::{Command, Purpose};
use crate::app::composer::{FilesDraft, ReplyTarget, before};
use crate::app::model::AppModel;
use crate::app::model::attach::Place;
use crate::app::states::ServerStates;
use crate::files::transfer::Content;
use crate::i18n::{FilesText, TransferText, TransferWhy, Translated};
use crate::servers::{RequestError, ServerId};
use crate::state::draft_files::{DraftFile, DraftFileStatus};

/// A file to send, for the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UploadOrder {
    pub(crate) server: ServerId,
    pub(crate) send: SendId,
    /// Rank of the file in its send.
    pub(crate) index: usize,
    pub(crate) target: UploadTarget,
    /// What `begin_upload` announces.
    pub(crate) spec: UploadSpec,
    /// The bytes of the file.
    pub(crate) content: Content,
    /// Thumbnail of an image, sent after the file.
    pub(crate) thumbnail: Option<Arc<[u8]>>,
}

impl AppModel {
    /// Enter in a channel whose draft has files: `None` if it has none
    /// (an ordinary message).
    pub(crate) fn send_files(
        &mut self,
        place: Place,
        states: &dyn ServerStates,
    ) -> Option<Vec<Command>> {
        if self.composer.editing().is_some() || !self.attached.has_files(place) {
            return None;
        }
        if self.attached.preparing(place) {
            self.notice = Some(Translated::new(|lang| {
                TransferText::StillPreparing.text(lang)
            }));
            return Some(Vec::new());
        }
        let Some(FilesDraft::New(body, reply)) = self.composer.take_with_files(&mut self.revisions)
        else {
            return Some(Vec::new());
        };
        let files = self.attached.take_ready(place);
        let orders: Vec<_> = files
            .iter()
            .enumerate()
            .filter_map(|(index, file)| upload_order(place, index, file))
            .collect();
        let send = self.files.outbox.start(place, body, reply, files);
        let mut commands: Vec<Command> = orders
            .into_iter()
            .map(|order| Command::Upload(Box::new(order(send))))
            .collect();
        commands.extend(self.return_to_latest(place.0, place.1, states));
        Some(commands)
    }

    /// An upload granted: kept, or cancelled if its send no longer is.
    pub(crate) fn upload_begun(
        &mut self,
        server: ServerId,
        send: SendId,
        index: usize,
        upload: UploadId,
    ) -> Vec<Command> {
        if self.files.outbox.begun(send, index, upload) {
            return Vec::new();
        }
        vec![cancel_upload(server, upload)]
    }

    /// A file received whole; the last one posts the message.
    pub(crate) fn upload_sent(
        &mut self,
        send: SendId,
        index: usize,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(uploads) = self.files.outbox.sent(send, index) else {
            return Vec::new();
        };
        let Some(outgoing) = self.files.outbox.all().iter().find(|sent| sent.id == send) else {
            return Vec::new();
        };
        let (server, channel) = outgoing.place;
        let reply_to = outgoing.reply.as_ref().map(|target| target.message);
        match post(channel, outgoing.body.clone(), uploads, reply_to) {
            Some(message) => {
                let mut commands = vec![Command::Request {
                    server,
                    message,
                    purpose: Purpose::SendFiles(send),
                }];
                commands.extend(self.return_to_latest(server, channel, states));
                commands
            }
            None => self.upload_failed(
                send,
                index,
                TransferWhy::Refused(ErrorCode::MalformedMessage),
            ),
        }
    }

    /// A file not sent: the whole send comes back, the other uploads
    /// stop.
    pub(crate) fn upload_failed(
        &mut self,
        send: SendId,
        index: usize,
        why: TransferWhy,
    ) -> Vec<Command> {
        let Some(failed) = self.files.outbox.take(send) else {
            return Vec::new();
        };
        let name = failed
            .files
            .get(index)
            .map(|file| file.draft.name.to_string())
            .unwrap_or_default();
        self.give_back(failed, Some(TransferText::SendFailed { name, why }))
    }

    /// Answer to the message of a send: posted, or refused and given back.
    pub(crate) fn files_posted(
        &mut self,
        send: SendId,
        result: Result<(), RequestError>,
    ) -> Vec<Command> {
        let Some(posted) = self.files.outbox.take(send) else {
            return Vec::new();
        };
        let Err(error) = result else {
            return Vec::new();
        };
        let why = request_why(&error);
        self.give_back(posted, Some(TransferText::PostFailed(why)))
    }

    /// "Cancel" of a send still sending its files (F237).
    pub(crate) fn cancel_send(&mut self, send: SendId) -> Vec<Command> {
        match self.files.outbox.cancel(send) {
            Some(cancelled) => self.give_back(cancelled, None),
            None => Vec::new(),
        }
    }

    /// Text and files of a send back into the draft of their channel, with
    /// the reason; the uploads it holds are stopped and cancelled.
    fn give_back(&mut self, send: Send, reason: Option<TransferText>) -> Vec<Command> {
        let stop = Command::CancelUploads {
            server: send.place.0,
            send: send.id,
            uploads: send.uploads(),
        };
        if self.slot(send.place.0).is_none() {
            return vec![stop];
        }
        let files: Vec<DraftFile> = send.files.into_iter().map(|file| file.draft).collect();
        let too_many = self.attached.restore(send.place, files) > 0;
        if reason.is_some() || too_many {
            self.notice = Some(Translated::new(move |lang| {
                let mut text = reason.as_ref().map(|reason| reason.text(lang));
                if too_many {
                    let more = FilesText::TooMany.text(lang);
                    text = Some(text.map_or_else(|| more.clone(), |text| format!("{text} {more}")));
                }
                text.unwrap_or_default()
            }));
        }
        self.give_back_text(send.place, send.body, send.reply);
        vec![stop]
    }

    fn give_back_text(
        &mut self,
        place: Place,
        body: Option<MessageBody>,
        reply: Option<ReplyTarget>,
    ) {
        if self.current() == Some(place) {
            if let Some(body) = body {
                self.composer.give_back(&body, &mut self.revisions);
            }
            if let Some(target) = reply {
                self.composer.give_back_reply(target);
            }
        } else if let Some(body) = body {
            // Another channel: its strip went with it when it was left
            // (F211), so the target goes too; the text stays.
            let draft = self.drafts.entry(place).or_default();
            *draft = before(body.as_str(), draft);
        }
    }
}

/// Order of the upload of a ready file; the send's identifier comes once
/// the send exists.
fn upload_order(
    (server, channel_id): Place,
    index: usize,
    file: &DraftFile,
) -> Option<impl FnOnce(SendId) -> UploadOrder + use<>> {
    let DraftFileStatus::Ready(ready) = &file.status else {
        return None;
    };
    let content: UploadContent = ready.content();
    let spec = UploadSpec {
        name: file.name.clone(),
        size: ready.size(),
        content,
    };
    let bytes = ready.body.content();
    let thumbnail = ready
        .preview
        .as_ref()
        .map(|preview| preview.thumbnail.shared());
    Some(move |send| UploadOrder {
        server,
        send,
        index,
        target: UploadTarget::Channel { channel_id },
        spec,
        content: bytes,
        thumbnail,
    })
}

/// `send_message` of a send whose files are received.
fn post(
    channel_id: ChannelId,
    body: Option<MessageBody>,
    uploads: Vec<UploadId>,
    reply_to: Option<MessageId>,
) -> Option<ClientMessage> {
    let uploads = UploadIds::new(uploads).ok()?;
    let content = OutgoingContent::new(body, uploads).ok()?;
    Some(ClientMessage::SendMessage {
        channel_id,
        content,
        reply_to,
    })
}

/// `cancel_upload` of an upload no longer wanted, or that the server keeps
/// waiting.
pub(crate) fn cancel_upload(server: ServerId, upload_id: UploadId) -> Command {
    Command::Request {
        server,
        message: ClientMessage::Files(FileRequest::CancelUpload { upload_id }),
        purpose: Purpose::CancelUpload,
    }
}

/// Why a request failed, in the words of a transfer.
pub(crate) fn request_why(error: &RequestError) -> TransferWhy {
    match error {
        RequestError::Rejected(code) => TransferWhy::Refused(code.clone()),
        RequestError::UnknownServer
        | RequestError::NotConnected
        | RequestError::StillRunning
        | RequestError::Interrupted
        | RequestError::Reserved
        | RequestError::Inconsistent => TransferWhy::Lost,
    }
}

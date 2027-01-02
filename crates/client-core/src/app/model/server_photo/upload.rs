//! The picture of the server sent (F361): "Save" of the preview sends it
//! by `begin_upload` of target `server_photo`, then `set_server_photo`;
//! the upload outlives the dialog, "Save" was the decision. The answers
//! of `set_server_photo` and `remove_server_photo`: accepted, the dialog
//! closes; refused, the reason is said in the dialog, or in the banner
//! once it is closed.

use disvoice_protocol::{DirectRequest, ErrorCode, UploadId, UploadTarget};

use super::super::super::command::Command;
use super::super::super::intent::SendId;
use super::super::super::panels::profile::{PartState, PhotoStage};
use super::super::super::time::TimeZoneChoice;
use super::super::AppModel;
use super::super::profile::{request_text, transfer_text, upload_gone, upload_order};
use super::super::transfers::TransferEvent;
use super::super::transfers::sending::cancel_upload;
use super::{ServerPhotoStep, photo_request};
use crate::i18n::{ServerPhotoLabel, ServerPhotoText, TransferWhy, Translated};
use crate::profile::PhotoRefusal;
use crate::servers::{RequestError, ServerId};

/// The picture of a server being sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PhotoUpload {
    server: ServerId,
    send: SendId,
    /// Granted by the server.
    upload: Option<UploadId>,
}

/// What the picture of the server holds outside the dialog: the request
/// on its way outlives it, so that a dialog opened again stays busy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ServerPhotoWork {
    upload: Option<PhotoUpload>,
    /// `remove_server_photo` sent, its answer awaited.
    removing: Option<ServerId>,
}

impl ServerPhotoWork {
    /// The request of a picture of a server on its way, if any: one at a
    /// time, sending or removing.
    pub(crate) fn busy(&self) -> Option<ServerPhotoStep> {
        match (self.upload, self.removing) {
            (Some(_), _) => Some(ServerPhotoStep::Set),
            (None, Some(_)) => Some(ServerPhotoStep::Remove),
            (None, None) => None,
        }
    }

    /// `remove_server_photo` sent to `server`.
    pub(super) fn removal_sent(&mut self, server: ServerId) {
        self.removing = Some(server);
    }
}

impl AppModel {
    /// "Save" of the preview: `begin_upload` of target `server_photo`,
    /// then its bytes.
    pub(super) fn save_server_photo(&mut self) -> Vec<Command> {
        if self.server_photo_work.busy().is_some() {
            return Vec::new();
        }
        let Some(dialog) = self.server_photo_dialog() else {
            return Vec::new();
        };
        let PhotoStage::Preview(_, photo) = &dialog.stage else {
            return Vec::new();
        };
        let (server, photo) = (dialog.server, photo.clone());
        // A send is reserved only for a previewed picture.
        let send = self.files.outbox.reserve();
        let order = upload_order((server, send), &photo, UploadTarget::ServerPhoto);
        let Some(dialog) = self.server_photo_dialog() else {
            return Vec::new();
        };
        let Some(order) = order else {
            dialog.stage = PhotoStage::Refused(PhotoRefusal::Encoding);
            return Vec::new();
        };
        dialog.stage = PhotoStage::Idle;
        dialog.state = PartState::Saving;
        self.server_photo_work.upload = Some(PhotoUpload {
            server,
            send,
            upload: None,
        });
        vec![Command::Upload(Box::new(order))]
    }

    /// A step of the upload of the picture of the server; any other
    /// transfer is handed back.
    pub(in super::super) fn server_photo_transfer(
        &mut self,
        event: TransferEvent,
    ) -> Result<Vec<Command>, TransferEvent> {
        let Some(sending) = self.server_photo_work.upload else {
            return self.server_photo_fetch(event);
        };
        let server = sending.server;
        match event {
            TransferEvent::Begun { send, upload, .. } if send == sending.send => {
                self.server_photo_work.upload = Some(PhotoUpload {
                    upload: Some(upload),
                    ..sending
                });
                Ok(Vec::new())
            }
            TransferEvent::Sent { send, .. } if send == sending.send => {
                let Some(upload_id) = sending.upload else {
                    self.server_photo_work.upload = None;
                    self.photo_step_ended(server, PartState::Failed(transfer_text(None)));
                    return Ok(Vec::new());
                };
                let request = DirectRequest::SetServerPhoto { upload_id };
                Ok(vec![photo_request(server, request, ServerPhotoStep::Set)])
            }
            // Begun on the server: its upload is cancelled there too.
            TransferEvent::UploadFailed { send, why, .. } if send == sending.send => {
                self.server_photo_work.upload = None;
                self.photo_step_ended(server, PartState::Failed(upload_text(why)));
                let cancel = sending.upload.map(|upload| cancel_upload(server, upload));
                Ok(cancel.into_iter().collect())
            }
            other => self.server_photo_fetch(other),
        }
    }

    /// `ack` or refusal of `set_server_photo` or `remove_server_photo`.
    pub(crate) fn server_photo_answered(
        &mut self,
        server: ServerId,
        step: ServerPhotoStep,
        result: Result<(), RequestError>,
    ) -> Vec<Command> {
        let mut commands = Vec::new();
        if step == ServerPhotoStep::Remove {
            self.server_photo_work.removing = None;
        }
        if step == ServerPhotoStep::Set
            && let Some(sending) = self.server_photo_work.upload.take()
            && let (Err(error), Some(upload)) = (&result, sending.upload)
            && !upload_gone(error)
        {
            // Still waiting on the server, counted in its quota.
            commands.push(cancel_upload(server, upload));
        }
        let state = match result {
            Ok(()) => PartState::Saved(self.storage.clock.now()),
            Err(error) => PartState::Failed(refusal_text(&error, self.zone)),
        };
        self.photo_step_ended(server, state);
        commands
    }

    /// Says how a step ended: accepted, the dialog of `server` closes;
    /// refused, the dialog says why, or the banner once it is closed.
    fn photo_step_ended(&mut self, server: ServerId, state: PartState) {
        let shown = self
            .server_photo_dialog()
            .filter(|dialog| dialog.server == server);
        match (shown, state) {
            (Some(_), PartState::Saved(_)) => {
                self.modals.pop();
            }
            (Some(dialog), state) => dialog.state = state,
            (None, PartState::Failed(why)) => {
                self.say(move |lang| ServerPhotoText::NotSaved(why.text(lang).to_owned()));
            }
            (None, PartState::Idle | PartState::Saving | PartState::Saved(_)) => {}
        }
    }
}

/// Refusals of the picture of the server in its own words; the others as
/// for the profile picture (F361). Every code is named: a new one must say
/// whether it has its own words here.
fn own_text(code: &ErrorCode) -> Option<Translated> {
    let label = match code {
        ErrorCode::ServerPhotoDisabled => ServerPhotoLabel::Disabled,
        ErrorCode::NotFound => ServerPhotoLabel::NoPhoto,
        ErrorCode::Forbidden => ServerPhotoLabel::Forbidden,
        ErrorCode::UnsupportedVersion { .. }
        | ErrorCode::MalformedMessage
        | ErrorCode::UnsupportedRequest
        | ErrorCode::AuthRequired
        | ErrorCode::AlreadyAuthenticated
        | ErrorCode::AuthenticationFailed
        | ErrorCode::WrongPassword
        | ErrorCode::PasswordRequired
        | ErrorCode::Banned { .. }
        | ErrorCode::ServerFull
        | ErrorCode::TooManyAttempts { .. }
        | ErrorCode::HandshakeTimeout
        | ErrorCode::InvalidState
        | ErrorCode::RoleCycle
        | ErrorCode::ChannelWouldOpen
        | ErrorCode::ConfirmationRequired { .. }
        | ErrorCode::HoldsHiddenChannel
        | ErrorCode::ChannelWouldBeHidden
        | ErrorCode::InvalidAdminToken
        | ErrorCode::NicknameTaken
        | ErrorCode::ShareLimitReached
        | ErrorCode::WebcamLimitReached
        | ErrorCode::InvalidConfig { .. }
        | ErrorCode::ConfigConflict { .. }
        | ErrorCode::DeletionsNotAllowed
        | ErrorCode::ConfigTooLarge
        | ErrorCode::ReactionLimitReached
        | ErrorCode::PinLimitReached
        | ErrorCode::FilesNotAllowed
        | ErrorCode::FileTooLarge { .. }
        | ErrorCode::TooManyUploads
        | ErrorCode::StorageQuotaReached { .. }
        | ErrorCode::UnknownUpload
        | ErrorCode::UploadIncomplete
        | ErrorCode::GifLibraryDisabled
        | ErrorCode::NotAGif
        | ErrorCode::TotalQuotaLocked
        | ErrorCode::ProfilePartDisabled
        | ErrorCode::AvatarTooLarge { .. }
        | ErrorCode::NotAnImage
        | ErrorCode::DirectUnavailable
        | ErrorCode::ConversationReadOnly
        | ErrorCode::DirectMessagesDisabled
        | ErrorCode::GroupsDisabled
        | ErrorCode::ConversationFull
        | ErrorCode::ConversationLimitReached
        | ErrorCode::BlockLimitReached
        | ErrorCode::InvalidTheme
        | ErrorCode::BackgroundTooLarge
        | ErrorCode::Internal
        | ErrorCode::Unknown => return None,
    };
    Some(Translated::new(move |lang| label.text(lang).to_owned()))
}

/// A refusal of `set_server_photo` or `remove_server_photo`.
fn refusal_text(error: &RequestError, zone: TimeZoneChoice) -> Translated {
    let own = if let RequestError::Rejected(code) = error {
        own_text(code)
    } else {
        None
    };
    own.unwrap_or_else(|| request_text(error, zone))
}

/// Why the upload of the picture failed.
fn upload_text(why: TransferWhy) -> Translated {
    let own = if let TransferWhy::Refused(code) = &why {
        own_text(code)
    } else {
        None
    };
    own.unwrap_or_else(|| transfer_text(Some(why)))
}

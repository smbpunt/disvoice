//! Profile picture from the "Profile" tab (F297, F298, F302): the chosen
//! file prepared outside the engine task, shown, then sent on "Save" with
//! `begin_upload` of target `avatar` and made my picture by `set_avatar`.
//! The upload outlives the tab: "Save" was the decision.

use std::path::PathBuf;
use std::sync::Arc;

use disvoice_protocol::{
    AvatarFormat, AvatarId, FileName, FileSize, ProfileRequest, UploadContent, UploadId,
    UploadSpec, UploadTarget,
};

use super::super::super::command::Command;
use super::super::super::intent::SendId;
use super::super::super::panels::profile::{PartState, PhotoStage, ProfilePart};
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::super::transfers::TransferEvent;
use super::super::transfers::sending::{UploadOrder, cancel_upload};
use super::answers::transfer_text;
use super::save::{Editing, save};
use super::{page_shown, profile_page, shown, shown_mut};
use crate::files::transfer::Content;
use crate::profile::{PhotoRefusal, PreparedPhoto};
use crate::servers::ServerId;

/// My picture being sent, the tab open or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PhotoUpload {
    server: ServerId,
    send: SendId,
    /// Granted by the server.
    upload: Option<UploadId>,
}

/// What the profile holds outside the tab.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ProfileWork {
    upload: Option<PhotoUpload>,
}

impl ProfileWork {
    /// Is my picture being sent to `server`?
    pub(crate) fn sending_to(&self, server: ServerId) -> bool {
        self.upload.is_some_and(|upload| upload.server == server)
    }

    /// Is my picture being sent, to any server? Only one at a time.
    pub(crate) fn sending(&self) -> bool {
        self.upload.is_some()
    }
}

impl AppModel {
    /// A file chosen in the system picker: prepared outside the engine
    /// task (F298).
    pub(super) fn photo_chosen(
        &mut self,
        path: PathBuf,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(Editing {
            mine, revisions, ..
        }) = self.editing(states, |features| features.photos)
        else {
            return Vec::new();
        };
        let ticket = revisions.next();
        mine.photo = PhotoStage::Preparing(ticket);
        mine.parts.photo = PartState::Idle;
        vec![Command::PreparePhoto { ticket, path }]
    }

    /// A picture prepared, or refused (F297): shown if the tab still
    /// waits for it, otherwise dropped.
    pub(crate) fn photo_prepared(
        &mut self,
        ticket: u64,
        outcome: Result<PreparedPhoto, PhotoRefusal>,
    ) -> Vec<Command> {
        // The same preparation serves the picture of the server (F361).
        if self.server_photo_awaits(ticket) {
            self.server_photo_prepared(ticket, outcome);
            return Vec::new();
        }
        let mine = profile_page(&mut self.panel).and_then(shown_mut);
        if let Some(mine) = mine
            && mine.photo == PhotoStage::Preparing(ticket)
        {
            mine.photo = match outcome {
                Ok(photo) => PhotoStage::Preview(ticket, photo),
                Err(refusal) => PhotoStage::Refused(refusal),
            };
        }
        Vec::new()
    }

    /// "Cancel" of the preview: nothing is sent.
    pub(super) fn cancel_photo(&mut self) -> Vec<Command> {
        if let Some(mine) = profile_page(&mut self.panel).and_then(shown_mut) {
            mine.photo = PhotoStage::Idle;
        }
        Vec::new()
    }

    /// "Save" of the preview: `begin_upload` of target `avatar`, then its
    /// bytes (F298).
    pub(super) fn save_photo(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        // The tab greys "Save" while a picture is being sent (F298).
        if self.profile.sending() {
            return Vec::new();
        }
        let Some(Editing { server, mine, .. }) = self.editing(states, |features| features.photos)
        else {
            return Vec::new();
        };
        let PhotoStage::Preview(_, photo) = &mine.photo else {
            return Vec::new();
        };
        let photo = photo.clone();
        // A send is reserved only for a previewed picture.
        let send = self.files.outbox.reserve();
        let order = upload_order((server, send), &photo, UploadTarget::Avatar);
        let Some(mine) = shown(&mut self.panel, server) else {
            return Vec::new();
        };
        let Some(order) = order else {
            mine.photo = PhotoStage::Refused(PhotoRefusal::Encoding);
            return Vec::new();
        };
        mine.photo = PhotoStage::Idle;
        mine.parts.photo = PartState::Saving;
        self.profile.upload = Some(PhotoUpload {
            server,
            send,
            upload: None,
        });
        vec![Command::Upload(Box::new(order))]
    }

    /// Second press on the trash of my picture (F302).
    pub(super) fn remove_photo(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        if self.removable_photo(states).is_none() {
            return Vec::new();
        }
        let Some(Editing {
            server, me, mine, ..
        }) = self.editing(states, |features| features.photos)
        else {
            return Vec::new();
        };
        mine.parts.photo = PartState::Saving;
        let request = ProfileRequest::RemoveAvatar { user_id: me };
        vec![save(server, request, ProfilePart::RemovePhoto)]
    }

    /// The picture that the "Profile" tab can remove now: neither while one
    /// is on its way, nor under a preview.
    pub(crate) fn removable_photo(
        &self,
        states: &dyn ServerStates,
    ) -> Option<(ServerId, &AvatarId)> {
        let (server, _) = self.editable(states, |features| features.photos)?;
        let (_, mine) = page_shown(self.panel.as_ref())?.mine.as_ref()?;
        let free = mine.parts.photo != PartState::Saving
            && !self.profile.sending_to(server)
            && !matches!(mine.photo, PhotoStage::Preview(..));
        mine.avatar().filter(|_| free).map(|photo| (server, photo))
    }

    /// A step of a transfer of my picture, of the picture of the server,
    /// of the GIF library, of a profile picture or of the theme of a server;
    /// any other is handed back.
    pub(crate) fn owned_transfer(
        &mut self,
        event: TransferEvent,
        states: &dyn ServerStates,
    ) -> Result<Vec<Command>, TransferEvent> {
        self.photo_transfer(event)
            .or_else(|event| self.server_photo_transfer(event))
            .or_else(|event| self.import_transfer(event))
            .or_else(|event| self.avatar_transfer(event))
            .or_else(|event| self.theme_transfer(event))
            .or_else(|event| self.background_transfer(event, states))
    }

    /// A step of the upload of my picture; any other transfer is handed
    /// back.
    fn photo_transfer(&mut self, event: TransferEvent) -> Result<Vec<Command>, TransferEvent> {
        let Some(sending) = self.profile.upload else {
            return Err(event);
        };
        let server = sending.server;
        match event {
            TransferEvent::Begun { send, upload, .. } if send == sending.send => {
                self.profile.upload = Some(PhotoUpload {
                    upload: Some(upload),
                    ..sending
                });
                Ok(Vec::new())
            }
            TransferEvent::Sent { send, .. } if send == sending.send => {
                let Some(upload_id) = sending.upload else {
                    self.photo_failed(server, transfer_text(None));
                    return Ok(Vec::new());
                };
                let request = ProfileRequest::SetAvatar { upload_id };
                Ok(vec![save(server, request, ProfilePart::Photo)])
            }
            // Begun on the server: its upload is cancelled there too.
            TransferEvent::UploadFailed { send, why, .. } if send == sending.send => {
                self.photo_failed(server, transfer_text(Some(why)));
                let cancel = sending.upload.map(|upload| cancel_upload(server, upload));
                Ok(cancel.into_iter().collect())
            }
            other => Err(other),
        }
    }

    /// The upload of my picture to `server` ended, accepted or not: its
    /// identifier on the server, if it was granted one.
    pub(super) fn photo_ended(&mut self, server: ServerId) -> Option<UploadId> {
        if !self.profile.sending_to(server) {
            return None;
        }
        self.profile.upload.take().and_then(|upload| upload.upload)
    }

    fn photo_failed(&mut self, server: ServerId, why: crate::i18n::Translated) {
        self.photo_ended(server);
        self.part_answered(server, ProfilePart::Photo, PartState::Failed(why));
    }
}

/// What `begin_upload` announces for this picture, my profile's or the
/// server's (`target`), and its bytes; the name is ignored by the server
/// for a picture.
pub(crate) fn upload_order(
    (server, send): (ServerId, SendId),
    photo: &PreparedPhoto,
    target: UploadTarget,
) -> Option<UploadOrder> {
    let name = match photo.format {
        AvatarFormat::Png => "avatar.png",
        AvatarFormat::Jpeg => "avatar.jpg",
        AvatarFormat::Webp => "avatar.webp",
    };
    let size = u64::try_from(photo.bytes.len()).ok()?;
    Some(UploadOrder {
        server,
        send,
        index: 0,
        target,
        spec: UploadSpec {
            name: FileName::new(name).ok()?,
            size: FileSize::new(size).ok()?,
            content: UploadContent::Avatar {
                format: photo.format,
                side: photo.side,
            },
        },
        content: Content::Memory(Arc::clone(&photo.bytes)),
        thumbnail: None,
    })
}

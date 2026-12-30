//! What a server is asked about its theme (F506): `begin_upload` and the
//! bytes of the image if there is one, then `set_server_theme`; or
//! `remove_server_theme`. Nothing is applied here: the server announces the
//! change to everyone, this client included.

use disvoice_protocol::{
    BackgroundDimensions, BackgroundFormat, ClientMessage, ErrorCode, FileName, FileSize,
    ThemeRequest, UploadContent, UploadSpec, UploadTarget,
};

use super::super::super::command::{Command, Purpose};
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::super::transfers::TransferEvent;
use super::super::transfers::sending::{UploadOrder, request_why};
use super::{AdminThemes, Failure, Given, Offer, SendId, Since, Step, Upload, announced};
use crate::app::backdrop::BackdropPicture;
use crate::files::transfer::Content;
use crate::i18n::TransferWhy;
use crate::servers::{RequestError, ServerId};

/// Of no use to the server, which names the file itself.
const NAME: &str = "background.jpg";

impl AppModel {
    /// "Give to the server", or "Try again": an image the server already
    /// received is not sent twice.
    pub(super) fn give_theme(
        &mut self,
        server: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let mut offer = match self.admin_themes.take(server) {
            Step::Offered(offer) => offer,
            step => {
                self.admin_themes.put(server, step);
                return Vec::new();
            }
        };
        offer.failure = None;
        let image = offer.theme.picture.clone();
        let Some(image) = image.filter(|_| offer.upload.is_none()) else {
            return self.set_server_theme(server, offer, states);
        };
        let send = self.files.outbox.reserve();
        let Some(order) = upload_order((server, send), &image) else {
            // Never: the image was prepared within these bounds.
            offer.failure = Some(Failure::NotDone(TransferWhy::Unreadable));
            self.admin_themes.put(server, Step::Offered(offer));
            return Vec::new();
        };
        offer.upload = Some(Upload { send, id: None });
        self.admin_themes.put(server, Step::Uploading(offer));
        vec![Command::Upload(Box::new(order))]
    }

    fn set_server_theme(
        &mut self,
        server: ServerId,
        offer: Offer,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let ticket = self.revisions.next();
        let request = ThemeRequest::SetServerTheme {
            values: offer.values.clone(),
            background: offer.upload.and_then(|upload| upload.id),
        };
        let since = Since::Nothing(announced(states, server));
        let step = Step::Setting(offer, ticket, since);
        self.admin_themes.put(server, step);
        vec![request_to(server, request, ticket)]
    }

    /// The trash, pressed twice: nothing leaves while something else is in
    /// progress, or without a theme.
    pub(super) fn remove_server_theme(
        &mut self,
        server: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let step = self.admin_themes.take(server);
        if step.busy() || announced(states, server).is_none() {
            self.admin_themes.put(server, step);
            return Vec::new();
        }
        let ticket = self.revisions.next();
        let step = Step::Removing(ticket, step.into_offer());
        self.admin_themes.put(server, step);
        vec![request_to(server, ThemeRequest::RemoveServerTheme, ticket)]
    }

    /// A step of the upload of the image of a theme; any other transfer is
    /// handed back.
    pub(crate) fn background_transfer(
        &mut self,
        event: TransferEvent,
        states: &dyn ServerStates,
    ) -> Result<Vec<Command>, TransferEvent> {
        let (TransferEvent::Begun { send, .. }
        | TransferEvent::Sent { send, .. }
        | TransferEvent::UploadFailed { send, .. }) = &event
        else {
            return Err(event);
        };
        let Some((server, mut offer)) = self.admin_themes.uploading(*send) else {
            return Err(event);
        };
        Ok(match event {
            TransferEvent::Begun { upload, .. } => {
                offer.upload = offer.upload.map(|sending| Upload {
                    id: Some(upload),
                    ..sending
                });
                self.admin_themes.put(server, Step::Uploading(offer));
                Vec::new()
            }
            TransferEvent::Sent { .. } => self.set_server_theme(server, offer, states),
            TransferEvent::UploadFailed { why, .. } => {
                self.admin_themes.abandon(server, offer.clone());
                offer.upload = None;
                offer.failure = Some(Failure::NotDone(why));
                self.admin_themes.put(server, Step::Offered(offer));
                Vec::new()
            }
            _ => Vec::new(),
        })
    }

    /// Answer to `set_server_theme` or to `remove_server_theme`, if it is the
    /// one awaited.
    pub(crate) fn theme_change_answered(
        &mut self,
        server: ServerId,
        ticket: u64,
        result: Result<(), RequestError>,
    ) {
        // Otherwise that of a request of before I lost the right, or left.
        if !self.admin_themes.asked(server, ticket) {
            return;
        }
        let step = match (self.admin_themes.take(server), result) {
            (Step::Setting(offer, _, since), Ok(())) => {
                self.admin_themes.given(
                    server,
                    Given {
                        theme: offer.theme,
                        since,
                    },
                );
                Step::Given
            }
            (Step::Setting(offer, ..), Err(error)) => {
                Step::Offered(self.admin_themes.refused(server, offer, &error))
            }
            (Step::Removing(_, offer), Ok(())) => {
                // Refused for want of room, most often: there is some now.
                Step::resumed(offer.map(|offer| Offer {
                    failure: None,
                    ..offer
                }))
            }
            (Step::Removing(_, offer), Err(error)) => Step::NotRemoved(failure(&error), offer),
            (step, _) => step,
        };
        self.admin_themes.put(server, step);
    }
}

impl AdminThemes {
    /// Is it the answer to `ticket` that `server` is awaited for?
    fn asked(&self, server: ServerId, ticket: u64) -> bool {
        let step = self.get(server).map(|work| &work.step);
        matches!(step, Some(Step::Setting(_, asked, _) | Step::Removing(asked, _)) if *asked == ticket)
    }

    /// Takes the offer whose image is sent under `send`.
    fn uploading(&mut self, send: SendId) -> Option<(ServerId, Offer)> {
        let (server, work) = self.works.iter_mut().find(|(_, work)| {
            matches!(&work.step, Step::Uploading(offer)
                if offer.upload.is_some_and(|upload| upload.send == send))
        })?;
        let offer = std::mem::take(&mut work.step).into_offer()?;
        Some((*server, offer))
    }

    fn given(&mut self, server: ServerId, given: Given) {
        self.works.entry(server).or_default().given = Some(given);
    }

    /// The offer after the server refused it: its image serves again, unless
    /// it is the one refused, or no longer there.
    fn refused(&mut self, server: ServerId, mut offer: Offer, error: &RequestError) -> Offer {
        offer.failure = Some(failure(error));
        match error {
            RequestError::Rejected(ErrorCode::NotAnImage | ErrorCode::UnknownUpload) => {
                offer.upload = None;
            }
            RequestError::Rejected(ErrorCode::UploadIncomplete) => {
                self.abandon(server, offer.clone());
                offer.upload = None;
            }
            _ => {}
        }
        offer
    }
}

fn failure(error: &RequestError) -> Failure {
    match error {
        RequestError::Interrupted => Failure::Unanswered,
        error => Failure::NotDone(request_why(error)),
    }
}

fn request_to(server: ServerId, request: ThemeRequest, ticket: u64) -> Command {
    Command::Request {
        server,
        message: ClientMessage::Theme(request),
        purpose: Purpose::ServerTheme(ticket),
    }
}

/// What `begin_upload` announces for this image, and its bytes.
fn upload_order(
    (server, send): (ServerId, SendId),
    image: &BackdropPicture,
) -> Option<UploadOrder> {
    let (width, height) = image.sides().ok()?;
    let content = image.shared();
    Some(UploadOrder {
        server,
        send,
        index: 0,
        target: UploadTarget::ThemeBackground,
        spec: UploadSpec {
            name: FileName::new(NAME).ok()?,
            size: FileSize::new(content.len() as u64).ok()?,
            content: UploadContent::Background {
                format: BackgroundFormat::Jpeg,
                dimensions: BackgroundDimensions::new(width.into(), height.into()).ok()?,
            },
        },
        content: Content::Memory(content),
        thumbnail: None,
    })
}

//! The picture of the server in the model (F361 to F366, F377): the
//! dialog of an admin, opened from the server menu, where a picture is
//! chosen, prepared by the same preparation as the profile picture,
//! previewed, then sent on "Save" ([`upload`]); « Retirer la photo ? »
//! before `remove_server_photo`. The dialog closes when its server is no
//! longer connected, when I am no longer its admin, or when it disables
//! its picture (F366). The tiles' pictures: [`cache`].

mod cache;
mod upload;

use std::path::PathBuf;

use disvoice_protocol::{ClientMessage, DirectRequest, FeatureState, Role};

use super::super::command::{Command, Purpose};
use super::super::field_text::Changes;
use super::super::intent::ServerPhotoIntent;
use super::super::modal::Modal;
use super::super::panels::profile::{PartState, PhotoStage};
use super::super::states::ServerStates;
use super::AppModel;
use crate::profile::{PhotoRefusal, PreparedPhoto};
use crate::servers::ServerId;
pub(crate) use upload::ServerPhotoWork;

/// The dialog « Photo du serveur » (F361).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ServerPhotoDialog {
    pub(crate) server: ServerId,
    /// The chosen picture, until it is sent.
    pub(crate) stage: PhotoStage,
    /// Sending or removing, and how it ended.
    pub(crate) state: PartState,
    /// « Retirer la photo ? » is shown (F377).
    pub(crate) confirming: bool,
}

impl ServerPhotoDialog {
    fn new(server: ServerId) -> Self {
        Self {
            server,
            stage: PhotoStage::Idle,
            state: PartState::Idle,
            confirming: false,
        }
    }

    /// A chosen picture is in progress: a click outside does not lose it.
    pub(crate) fn changes(&self) -> Changes {
        Changes::when(self.stage != PhotoStage::Idle || self.confirming)
    }
}

/// Request of the dialog whose answer is awaited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ServerPhotoStep {
    /// `set_server_photo`.
    Set,
    /// `remove_server_photo`.
    Remove,
}

/// Can I change the picture of `server` now: connected, its admin, and
/// the server enables it (F361, F366)?
pub(crate) fn allowed(model: &AppModel, server: ServerId, states: &dyn ServerStates) -> bool {
    let online = model.slot(server).is_some_and(super::Slot::is_online);
    states.state(server).is_some_and(|state| {
        online
            && state.role() == Role::Admin
            && state.features().server_photo == FeatureState::Enabled
    })
}

impl AppModel {
    pub(super) fn server_photo_intent(
        &mut self,
        action: ServerPhotoIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            ServerPhotoIntent::Open(server) => {
                if allowed(self, server, states) {
                    self.modals
                        .push(Modal::ServerPhoto(Box::new(ServerPhotoDialog::new(server))));
                }
                Vec::new()
            }
            ServerPhotoIntent::Chosen(path) => self.server_photo_chosen(path),
            ServerPhotoIntent::Save => self.save_server_photo(),
            ServerPhotoIntent::CancelPreview => {
                if let Some(dialog) = self.server_photo_dialog() {
                    dialog.stage = PhotoStage::Idle;
                }
                Vec::new()
            }
            ServerPhotoIntent::Remove => {
                self.ask_photo_removal(states);
                Vec::new()
            }
            ServerPhotoIntent::ConfirmRemove => self.remove_server_photo(),
        }
    }

    /// The dialog, if it is the window in front.
    pub(crate) fn server_photo_dialog(&mut self) -> Option<&mut ServerPhotoDialog> {
        match self.modals.front_mut() {
            Some(Modal::ServerPhoto(dialog)) => Some(dialog),
            Some(_) | None => None,
        }
    }

    /// A file chosen in the system picker: prepared outside the engine
    /// task, by the preparation of the profile picture (F361, F298).
    fn server_photo_chosen(&mut self, path: PathBuf) -> Vec<Command> {
        let ticket = self.revisions.next();
        let Some(dialog) = self.server_photo_dialog() else {
            return Vec::new();
        };
        if dialog.state == PartState::Saving {
            return Vec::new();
        }
        dialog.stage = PhotoStage::Preparing(ticket);
        dialog.state = PartState::Idle;
        dialog.confirming = false;
        vec![Command::PreparePhoto { ticket, path }]
    }

    /// Is the dialog waiting for the picture prepared under `ticket`?
    pub(crate) fn server_photo_awaits(&self, ticket: u64) -> bool {
        matches!(
            self.modals.front(),
            Some(Modal::ServerPhoto(dialog)) if dialog.stage == PhotoStage::Preparing(ticket)
        )
    }

    /// The picture prepared under `ticket`, or refused (F297): shown.
    pub(crate) fn server_photo_prepared(
        &mut self,
        ticket: u64,
        outcome: Result<PreparedPhoto, PhotoRefusal>,
    ) {
        if let Some(dialog) = self.server_photo_dialog()
            && dialog.stage == PhotoStage::Preparing(ticket)
        {
            dialog.stage = match outcome {
                Ok(photo) => PhotoStage::Preview(ticket, photo),
                Err(refusal) => PhotoStage::Refused(refusal),
            };
        }
    }

    /// "Remove the picture": « Retirer la photo ? » when the server has
    /// one, nothing is previewed and no request of a picture of a server
    /// is on its way, even from a dialog closed since (F377): a removal
    /// never races an upload. A refused file or a preparation is dropped.
    fn ask_photo_removal(&mut self, states: &dyn ServerStates) {
        let Some(server) = self.server_photo_dialog().map(|dialog| dialog.server) else {
            return;
        };
        let has_photo = states
            .state(server)
            .is_some_and(|state| state.server_photo().is_some());
        let busy = self.server_photo_work.busy().is_some();
        if let Some(dialog) = self.server_photo_dialog()
            && has_photo
            && !busy
            && dialog.state != PartState::Saving
            && !matches!(dialog.stage, PhotoStage::Preview(..))
        {
            dialog.stage = PhotoStage::Idle;
            dialog.confirming = true;
        }
    }

    /// "Remove" of « Retirer la photo ? »: `remove_server_photo` (F362).
    fn remove_server_photo(&mut self) -> Vec<Command> {
        let Some(dialog) = self
            .server_photo_dialog()
            .filter(|dialog| dialog.confirming)
        else {
            return Vec::new();
        };
        dialog.confirming = false;
        dialog.stage = PhotoStage::Idle;
        dialog.state = PartState::Saving;
        let server = dialog.server;
        self.server_photo_work.removal_sent(server);
        vec![photo_request(
            server,
            DirectRequest::RemoveServerPhoto,
            ServerPhotoStep::Remove,
        )]
    }

    /// Escape on the dialog: « Retirer la photo ? » first, then the dialog
    /// (F377); `false` if the dialog is not in front.
    pub(super) fn cancel_server_photo(&mut self) -> bool {
        let Some(dialog) = self.server_photo_dialog() else {
            return false;
        };
        if dialog.confirming {
            dialog.confirming = false;
        } else {
            self.modals.pop();
        }
        true
    }

    /// The dialog closes when its picture can no longer be changed.
    pub(super) fn settle_server_photo_dialog(&mut self, states: &dyn ServerStates) {
        let refused: Vec<ServerId> = self
            .slots
            .iter()
            .map(|slot| slot.id)
            .filter(|server| !allowed(self, *server, states))
            .collect();
        self.modals.retain(|modal| match modal {
            Modal::ServerPhoto(dialog) => !refused.contains(&dialog.server),
            Modal::Fingerprint(_)
            | Modal::InviteMismatch(_)
            | Modal::Password(_)
            | Modal::ConfirmRemoval(_)
            | Modal::ConfirmLeave(..)
            | Modal::ConfirmRemove(..)
            | Modal::OpenLink(_) => true,
        });
    }
}

/// A request of the dialog, its `ack` awaited.
fn photo_request(server: ServerId, request: DirectRequest, step: ServerPhotoStep) -> Command {
    Command::Request {
        server,
        message: ClientMessage::Direct(request),
        purpose: Purpose::ServerPhoto(step),
    }
}

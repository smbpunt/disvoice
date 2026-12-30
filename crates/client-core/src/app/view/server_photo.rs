//! The dialog « Photo du serveur » on screen (F361, F362, F364, F377):
//! the tile of the server, with the preview of the chosen picture or the
//! server's own, what is happening, the actions, the trash of the picture.

use std::sync::Arc;

use super::super::arming::ArmTarget;
use super::super::intent::{Intent, ServerPhotoIntent};
use super::super::interface_prefs::ProfilePhotos;
use super::super::model::AppModel;
use super::super::model::photos::PhotoKey;
use super::super::model::server_photo::{ServerPhotoDialog, ServerPhotoStep};
use super::super::monogram::Monogram;
use super::super::panels::profile::{PartState, PhotoStage};
use super::super::states::ServerStates;
use super::{ConfirmView, server_items};
use crate::i18n::{GestureLabel, Lang, ServerPhotoLabel};
use crate::profile::PhotoRefusal;

/// The dialog of the picture of a server, for an admin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerPhotoView {
    /// Initials and tint of the server, drawn under its picture.
    pub monogram: Monogram,
    /// Picture of the tile: the preview of the chosen picture, otherwise
    /// the server's; none while the pictures are hidden (F364).
    pub photo: Option<PhotoKey>,
    /// Bytes of the preview, offered to the picture cache under `photo`.
    pub preview: Option<Arc<[u8]>>,
    /// What is happening: preparing, preview, pictures hidden, sending.
    pub note: Option<String>,
    /// A refusal, of the client (F297) or of the server.
    pub error: Option<String>,
    /// "Choose a picture…" offered: the system picker, whose file the
    /// screen sends as [`ServerPhotoIntent::Chosen`]; not while busy or
    /// previewing.
    pub choose: bool,
    /// "Save" of a preview; `None` without one, or while a picture of a
    /// server is being sent.
    pub save: Option<Intent>,
    /// "Cancel" of a preview.
    pub cancel_preview: Option<Intent>,
    /// The trash of the server's picture, while it can be removed (F362).
    pub remove: Option<ConfirmView>,
}

fn act(action: ServerPhotoIntent) -> Intent {
    Intent::ServerPhoto(action)
}

/// The dialog `dialog`, as the screen draws it.
pub(super) fn view(
    model: &AppModel,
    dialog: &ServerPhotoDialog,
    states: &dyn ServerStates,
) -> ServerPhotoView {
    let lang = model.lang();
    let slot = model.slot(dialog.server);
    let state = states.state(dialog.server);
    let shown = model.interface.profile_photos == ProfilePhotos::Shown;
    // A request of a picture of a server still on its way, even from a
    // dialog closed since.
    let pending = model.server_photo_work.busy();
    let busy = dialog.state == PartState::Saving || pending.is_some();
    let preview = match &dialog.stage {
        PhotoStage::Preview(ticket, photo) => Some((*ticket, Arc::clone(&photo.bytes))),
        PhotoStage::Idle | PhotoStage::Preparing(_) | PhotoStage::Refused(_) => None,
    };
    let (photo, bytes) = match (&preview, shown) {
        (Some((ticket, bytes)), true) => (Some(PhotoKey::preview(*ticket)), Some(bytes.clone())),
        (Some(_), false) => (None, None),
        (None, _) => (
            slot.and_then(|slot| model.server_photo_key(slot, state)),
            None,
        ),
    };
    let name = slot.map_or_else(String::new, |slot| server_items::name(slot, state));
    ServerPhotoView {
        monogram: Monogram::of(&name),
        photo,
        preview: bytes,
        note: note(dialog, shown, (preview.is_some(), pending), lang),
        error: error(dialog, lang),
        choose: !busy && preview.is_none(),
        save: (preview.is_some() && !busy).then(|| act(ServerPhotoIntent::Save)),
        cancel_preview: preview
            .is_some()
            .then(|| act(ServerPhotoIntent::CancelPreview)),
        remove: removal(model, states),
    }
}

/// The trash of the server's picture, while it can be removed.
fn removal(model: &AppModel, states: &dyn ServerStates) -> Option<ConfirmView> {
    let (server, photo) = model.removable_server_photo(states)?;
    let target = ArmTarget::ServerPhoto(server, photo.clone());
    let lang = model.lang();
    let (hint, question) = (ServerPhotoLabel::Remove, GestureLabel::DeleteQuestion);
    let texts = (hint.text(lang), question.text(lang), hint.text(lang));
    Some(model.confirm_view(target, texts))
}

/// The line that says what is happening.
fn note(
    dialog: &ServerPhotoDialog,
    shown: bool,
    (previewing, pending): (bool, Option<ServerPhotoStep>),
    lang: Lang,
) -> Option<String> {
    let label = if dialog.state == PartState::Saving {
        ServerPhotoLabel::Saving
    } else if pending == Some(ServerPhotoStep::Set) {
        ServerPhotoLabel::Busy
    } else if pending == Some(ServerPhotoStep::Remove) {
        ServerPhotoLabel::Saving
    } else if matches!(dialog.stage, PhotoStage::Preparing(_)) {
        ServerPhotoLabel::Preparing
    } else if !shown {
        ServerPhotoLabel::Hidden
    } else if previewing {
        ServerPhotoLabel::PreviewHint
    } else {
        return None;
    };
    Some(label.text(lang).to_owned())
}

/// A refusal of the chosen file (F297), or of the server.
fn error(dialog: &ServerPhotoDialog, lang: Lang) -> Option<String> {
    if let PhotoStage::Refused(refusal) = &dialog.stage {
        let label = match refusal {
            PhotoRefusal::Gif => ServerPhotoLabel::GifRefused,
            PhotoRefusal::TooHeavy => ServerPhotoLabel::TooHeavy,
            PhotoRefusal::NotAnImage => ServerPhotoLabel::NotAnImage,
            PhotoRefusal::TooManyPixels => ServerPhotoLabel::TooManyPixels,
            PhotoRefusal::Encoding => ServerPhotoLabel::NotPrepared,
        };
        return Some(label.text(lang).to_owned());
    }
    match &dialog.state {
        PartState::Failed(why) => Some(why.text(lang).to_owned()),
        PartState::Idle | PartState::Saving | PartState::Saved(_) => None,
    }
}

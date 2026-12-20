//! The picture part of the "Profile" tab (F297, F298, F301, F302).

use std::sync::Arc;

use super::super::super::interface_prefs::ProfilePhotos;
use super::super::super::model::AppModel;
use super::super::super::panels::profile::{MyProfile, PhotoStage};
use super::{PartView, part};
use crate::i18n::{CommonLabel, Lang, ProfileLabel};
use crate::profile::PhotoRefusal;
use crate::servers::ServerId;

/// The picture part (F297, F298, F302).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhotoView {
    /// The chosen picture.
    pub stage: PhotoStageView,
    /// The server holds a picture of mine: it can be removed.
    pub has_photo: bool,
    /// Sending or removing.
    pub state: PartView,
    /// "Save" greyed: another picture is being sent, and this says so.
    pub blocked: Option<String>,
    /// "Hide profile pictures" is ticked (F301): this line says the
    /// pictures are hidden on this device, and no preview is shown.
    pub hidden: Option<String>,
    /// « Retirer la photo ? », while it is asked (F377): « Annuler »
    /// sends [`ProfileIntent::CancelRemovePhoto`](crate::app::ProfileIntent),
    /// « Retirer » `ConfirmRemovePhoto`.
    pub removal: Option<RemovalQuestionView>,
}

/// The small box « Retirer la photo ? » (F377).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovalQuestionView {
    /// « Retirer la photo ? ».
    pub question: String,
    /// « Annuler ».
    pub cancel: String,
    /// « Retirer », in red.
    pub remove: String,
}

/// The chosen picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhotoStageView {
    /// Nothing chosen.
    Idle,
    /// Being prepared.
    Preparing,
    /// Refused by the client, and why (F297).
    Refused(String),
    /// Prepared: its bytes, square, under the key `key`.
    Preview {
        /// Key of the preview, new for each chosen picture.
        key: u64,
        /// Encoded bytes.
        bytes: Arc<[u8]>,
    },
}

/// The picture part of my profile on `server`.
pub(super) fn view(model: &AppModel, server: ServerId, mine: &MyProfile, lang: Lang) -> PhotoView {
    let sending = model.profile.sending_to(server);
    PhotoView {
        stage: photo_stage(&mine.photo, lang),
        has_photo: mine.has_photo(),
        state: if sending {
            PartView::Saving
        } else {
            part(model, &mine.parts.photo)
        },
        blocked: (model.profile.sending() && !sending)
            .then(|| ProfileLabel::PhotoBusy.text(lang).to_owned()),
        hidden: match model.interface.profile_photos {
            ProfilePhotos::Hidden => Some(ProfileLabel::PhotosHidden.text(lang).to_owned()),
            ProfilePhotos::Shown => None,
        },
        removal: mine.confirm_removal.then(|| RemovalQuestionView {
            question: ProfileLabel::RemovePhotoQuestion.text(lang).to_owned(),
            cancel: CommonLabel::Cancel.text(lang).to_owned(),
            remove: ProfileLabel::Remove.text(lang).to_owned(),
        }),
    }
}

fn photo_stage(stage: &PhotoStage, lang: Lang) -> PhotoStageView {
    match stage {
        PhotoStage::Idle => PhotoStageView::Idle,
        PhotoStage::Preparing(_) => PhotoStageView::Preparing,
        PhotoStage::Refused(refusal) => {
            let label = match refusal {
                PhotoRefusal::Gif => ProfileLabel::GifRefused,
                PhotoRefusal::TooHeavy => ProfileLabel::TooHeavy,
                PhotoRefusal::NotAnImage => ProfileLabel::NotAnImage,
                PhotoRefusal::TooManyPixels => ProfileLabel::TooManyPixels,
                PhotoRefusal::Encoding => ProfileLabel::NotPrepared,
            };
            PhotoStageView::Refused(label.text(lang).to_owned())
        }
        PhotoStage::Preview(key, photo) => PhotoStageView::Preview {
            key: *key,
            bytes: Arc::clone(&photo.bytes),
        },
    }
}

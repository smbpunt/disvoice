//! Files attached to the draft of the displayed channel (F235): name,
//! size and thumbnail of each, or "Preparing…" while it is read.

use std::sync::Arc;

use super::super::model::AppModel;
use super::super::model::attach::Place;
use crate::i18n::{FilesLabel, file_size};
use crate::state::draft_files::{DraftFile, DraftFileId, DraftFileStatus};

/// A file attached to the draft.
#[derive(Clone, PartialEq, Eq)]
pub struct DraftFileView {
    /// Identifier, for the remove button (`FilesIntent::Remove`).
    pub id: DraftFileId,
    /// Name it will be sent under.
    pub name: String,
    /// Its size once prepared, "Preparing…" before.
    pub detail: String,
    /// Encoded thumbnail of an image (PNG or JPEG), once prepared.
    pub thumbnail: Option<Arc<[u8]>>,
    /// Label of the remove button.
    pub remove: String,
}

impl std::fmt::Debug for DraftFileView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct(stringify!(DraftFileView))
            .field("id", &self.id)
            .field("name", &self.name)
            .field("detail", &self.detail)
            .field(
                "thumbnail",
                &self.thumbnail.as_ref().map(|bytes| bytes.len()),
            )
            .field("remove", &self.remove)
            .finish()
    }
}

/// Files attached to the draft of `place`, in the order they were attached.
pub(super) fn draft_files(model: &AppModel, place: Place) -> Vec<DraftFileView> {
    let lang = model.lang();
    let Some(list) = model.attached.of(place) else {
        return Vec::new();
    };
    list.files()
        .iter()
        .map(|file: &DraftFile| {
            let (detail, thumbnail) = match &file.status {
                DraftFileStatus::Preparing(_) => {
                    (FilesLabel::Preparing.text(lang).to_owned(), None)
                }
                DraftFileStatus::Ready(ready) => (
                    file_size(ready.size().get(), lang),
                    ready
                        .preview
                        .as_ref()
                        .map(|preview| preview.thumbnail.shared()),
                ),
            };
            DraftFileView {
                id: file.id,
                name: file.name.as_str().to_owned(),
                detail,
                thumbnail,
                remove: FilesLabel::Remove.text(lang).to_owned(),
            }
        })
        .collect()
}

//! An admin removed the preview of one of my messages (F395): banner and
//! the sound "Profile changed by a moderator" (R2), to its author only (the
//! server sends `link_preview_moderated` to nobody else). A removal by the
//! author gives nothing.

use disvoice_protocol::LinkPreviewEvent;

use super::Alert;
use crate::audio::CueKind;
use crate::i18n::AlertText;

/// Sound and banner of a link preview event.
pub(super) fn alert(event: &LinkPreviewEvent) -> Alert {
    match event {
        LinkPreviewEvent::LinkPreviewModerated { .. } => {
            Alert::target(CueKind::ProfileModerated, AlertText::LinkPreviewRemoved)
        }
        LinkPreviewEvent::LinkPreviewAdded { .. }
        | LinkPreviewEvent::LinkPreviewRemoved { .. }
        | LinkPreviewEvent::LinkPreviewSettings(_) => Alert::default(),
    }
}

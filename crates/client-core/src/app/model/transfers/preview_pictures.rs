//! Pictures of the link previews of the displayed thread (F386, F388,
//! F393, F396, F427): the thumbnail of a card or of a direct image link
//! goes through the thumbnails of the thread, its display version through
//! the viewer. Only the previews shown count: one hidden by a spoiler, by
//! "Hide link previews" or by the server's setting has nothing fetched,
//! and what was on its way stops. A picture is asked for by its
//! identifier only, to the server of the message (`GET /previews/<id>`),
//! never by an address.

use disvoice_protocol::{ChatMessage, LinkPreview, MessageId, PreviewContent, PreviewPictureId};

use super::pictures::{FetchPart, fetch};
use super::thread_images::images;
use super::viewer::Viewer;
use crate::app::command::Command;
use crate::app::model::AppModel;
use crate::files::picture_id::PictureId;
use crate::files::thumbnails::Place;
use crate::files::transfer::MAX_PREVIEW_PICTURE_BYTES;
use crate::state::{PlaceInfo, ServerState};

/// The previews shown in the displayed thread, by message.
pub(super) type ShownPreviews<'a> = Vec<(MessageId, &'a LinkPreview)>;

/// Is `picture` the thumbnail of a preview shown?
pub(super) fn preview_shown(previews: &ShownPreviews<'_>, picture: &PreviewPictureId) -> bool {
    previews.iter().any(|(_, preview)| {
        preview
            .content()
            .thumbnail()
            .is_some_and(|thumbnail| thumbnail.id == *picture)
    })
}

/// Display version of a direct image link, for the viewer.
fn display_picture(preview: &LinkPreview) -> Option<PictureId> {
    match preview.content() {
        PreviewContent::Image { picture, .. } => Some(PictureId::Preview(picture.id.clone())),
        PreviewContent::Page { .. } | PreviewContent::Video { .. } => None,
    }
}

/// The pictures a viewer open on `shown` of `message` goes through: the
/// images of the message, or the image of its direct link while its
/// preview shows.
pub(super) fn viewer_pictures(
    message: &ChatMessage,
    shown: &PictureId,
    previews: &ShownPreviews<'_>,
) -> Vec<PictureId> {
    match shown {
        PictureId::File(_) => images(message)
            .map(|attachment| attachment.id.into())
            .collect(),
        PictureId::Preview(_) => previews
            .iter()
            .filter(|(id, _)| *id == message.id)
            .filter_map(|(_, preview)| display_picture(preview))
            .collect(),
    }
}

impl AppModel {
    /// The previews shown among the loaded messages of the thread `place`.
    pub(super) fn shown_previews<'a>(
        &self,
        state: &'a ServerState,
        place: Place,
    ) -> ShownPreviews<'a> {
        let Some(formatting) = state.place(place.1).map(PlaceInfo::formatting) else {
            return Vec::new();
        };
        state
            .messages(place.1)
            .into_iter()
            .filter_map(|message| {
                let shown = self.shown_preview(state, message, (place.0, place.1, formatting))?;
                Some((message.id, shown))
            })
            .collect()
    }

    /// Click on the image of a direct link (F386): the viewer opens on its
    /// display version, alone. A preview that no longer shows opens
    /// nothing.
    pub(super) fn open_preview_viewer(
        &mut self,
        place: Place,
        state: &ServerState,
        message: MessageId,
    ) -> Vec<Command> {
        let mut commands = self.close_viewer();
        self.files.pictures.stop_playing(place, &mut commands);
        let picture = self
            .shown_previews(state, place)
            .into_iter()
            .find(|(id, _)| *id == message)
            .and_then(|(_, preview)| display_picture(preview));
        let Some(picture) = picture else {
            return commands;
        };
        let Some(viewer) = Viewer::open(message, vec![picture.clone()], picture.clone()) else {
            return commands;
        };
        commands.push(fetch(
            place,
            picture,
            FetchPart::Whole,
            MAX_PREVIEW_PICTURE_BYTES,
        ));
        self.files.pictures.viewer = Some(viewer);
        commands
    }
}

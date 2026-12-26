//! The image viewer of the displayed thread (F242): opened on a picture,
//! moved by its arrows, closed by Esc, its button or a click beside. Its
//! whole image is fetched only here, and dropped when it closes or moves
//! on; one too large for the viewer is not fetched.

use disvoice_protocol::{FileId, MessageId};

use super::pictures::{drop_whole, start_whole};
use super::thread_images::{ThreadImages, images};
use super::viewer::{Viewer, Whole};
use crate::app::command::Command;
use crate::app::intent::ViewerStep;
use crate::app::model::AppModel;
use crate::files::display::PictureUse;
use crate::files::thumbnails::Place;
use crate::state::ServerState;

impl AppModel {
    /// Click on a thumbnail: the viewer opens on it; the GIFs of the
    /// thread stop first (the viewer may fetch the same file).
    pub(super) fn open_viewer(
        &mut self,
        place: Place,
        state: &ServerState,
        message: MessageId,
        file: FileId,
    ) -> Vec<Command> {
        let mut commands = self.close_viewer();
        self.files.pictures.stop_playing(place, &mut commands);
        let found = state
            .messages(place.1)
            .into_iter()
            .find(|loaded| loaded.id == message);
        let Some(found) = found else {
            return commands;
        };
        let files = images(found)
            .map(|attachment| attachment.id.into())
            .collect();
        let Some(mut viewer) = Viewer::open(message, files, file.into()) else {
            return commands;
        };
        if let Some(attachment) = images(found).find(|attachment| attachment.id == file) {
            viewer.whole = start_whole(place, attachment, PictureUse::Viewer, &mut commands);
        }
        self.files.pictures.viewer = Some(viewer);
        commands
    }

    /// Arrow of the viewer: the image beside, if any (no wrap).
    pub(super) fn step_viewer(
        &mut self,
        place: Place,
        state: &ServerState,
        step: ViewerStep,
    ) -> Vec<Command> {
        let Some(viewer) = self.files.pictures.viewer.as_mut() else {
            return Vec::new();
        };
        let mut commands = Vec::new();
        let left = (viewer.current().clone(), viewer.whole.clone());
        if !viewer.step(step) {
            return commands;
        }
        drop_whole(place, left.0, &left.1, &mut commands);
        // The image of a direct link is alone in its viewer: no step.
        let found = viewer
            .current()
            .file()
            .and_then(|file| ThreadImages::of(state, place.1).find(file));
        match found {
            Some(attachment) => {
                viewer.whole = start_whole(place, attachment, PictureUse::Viewer, &mut commands)
            }
            None => viewer.whole = Whole::Failed,
        }
        commands
    }

    /// Esc, the close button or a click beside: the viewer closes and its
    /// image is dropped.
    pub(crate) fn close_viewer(&mut self) -> Vec<Command> {
        let mut commands = Vec::new();
        if let (Some(viewer), Some(place)) = (self.files.pictures.viewer.take(), self.current()) {
            drop_whole(
                place,
                viewer.current().clone(),
                &viewer.whole,
                &mut commands,
            );
        }
        commands
    }

    /// Is the viewer open?
    pub(crate) fn viewer_open(&self) -> bool {
        self.files.pictures.viewer.is_some()
    }
}

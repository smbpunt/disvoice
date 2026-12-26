//! The pictures follow the displayed thread, after each intent and event
//! (F240 to F244, F386): what is fetched, cancelled, kept or closed.

use super::pictures::{FetchPart, Pictures, cancel, drop_whole, fetch};
use super::preview_pictures::{ShownPreviews, preview_shown, viewer_pictures};
use super::thread_images::ThreadImages;
use super::viewer::Followed;
use crate::app::command::Command;
use crate::app::model::AppModel;
use crate::app::states::ServerStates;
use crate::files::picture_id::PictureId;
use crate::files::thumbnails::Place;
use crate::state::ServerState;

/// The pictures of the loaded messages, of one pass.
struct ShownPictures<'a> {
    images: &'a ThreadImages<'a>,
    previews: &'a ShownPreviews<'a>,
}

impl ShownPictures<'_> {
    /// Is `picture` among the loaded messages, shown? A picture of a
    /// preview hidden is not.
    fn contains(&self, picture: &PictureId) -> bool {
        match picture {
            PictureId::File(file) => self.images.find(*file).is_some(),
            PictureId::Preview(id) => preview_shown(self.previews, id),
        }
    }
}

impl AppModel {
    /// After each intent and event: the pictures follow the displayed
    /// thread. Another thread drops everything (fetches cancelled); a file
    /// removed (edit, cleanup, reset, new session) leaves; the pictures
    /// near the visible zone that are loaded and not yet asked for are
    /// fetched, so a reloaded thread asks again for what it shows; a new
    /// session may ask again for the thumbnails that failed. A preview
    /// hidden (spoiler, setting, feature disabled: F393, F396) counts as
    /// absent: nothing of it is fetched, and what was on its way stops.
    /// Without a picture to follow, the messages are not read.
    pub(crate) fn settle_pictures(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let place = self.current();
        let mut commands = Vec::new();
        self.files.pictures.leave_former(place, &mut commands);
        let Some(place) = place else {
            return commands;
        };
        let online = self.slot(place.0).is_some_and(|slot| slot.is_online());
        let pictures = &mut self.files.pictures;
        if online && !pictures.online {
            pictures.thumbnails.renewed(place.0);
        }
        pictures.online = online;
        if pictures.nothing_to_follow() {
            return commands;
        }
        let Some(state) = states.state(place.0) else {
            return commands;
        };
        // The texts were parsed before the last screen, which drew what
        // `near` says: a preview the thread drew is decided here the same.
        let previews = self.shown_previews(state, place);
        let images = ThreadImages::of(state, place.1);
        let shown = ShownPictures {
            images: &images,
            previews: &previews,
        };
        let pictures = &mut self.files.pictures;
        pictures.follow_thread((place, state), &shown, &mut commands);
        self.settle_playing(place, &images, online, &mut commands);
        if online {
            let pictures = &mut self.files.pictures;
            pictures.fetch_near(place, &shown, &mut commands);
        }
        commands
    }
}

impl Pictures {
    /// The thread displayed is no longer the one followed: everything of
    /// the former one is dropped.
    fn leave_former(&mut self, place: Option<Place>, commands: &mut Vec<Command>) {
        let Some(former) = self.thumbnails.place() else {
            return;
        };
        if Some(former) == place {
            return;
        }
        let asked = self.thumbnails.follow(place);
        commands.extend(
            asked
                .into_iter()
                .map(|picture| cancel(former, picture, FetchPart::Thumbnail)),
        );
        self.stop_playing(former, commands);
        self.reserve.clear();
        if let Some(viewer) = self.viewer.take() {
            drop_whole(former, viewer.current().clone(), &viewer.whole, commands);
        }
    }

    /// Nothing drawn near the visible zone, fetched, playing, kept or
    /// opened.
    fn nothing_to_follow(&self) -> bool {
        self.thumbnails.is_idle()
            && self.hovered.is_none()
            && self.playing.is_empty()
            && self.reserve.is_empty()
            && self.viewer.is_none()
    }

    /// The thumbnails near the visible zone, present and not yet asked
    /// for, are fetched.
    fn fetch_near(
        &mut self,
        place: Place,
        pictures: &ShownPictures<'_>,
        commands: &mut Vec<Command>,
    ) {
        let fetched = self
            .thumbnails
            .refresh(place, |picture| pictures.contains(picture));
        commands.extend(
            fetched
                .into_iter()
                .map(|picture| fetch(place, picture, FetchPart::Thumbnail, 0)),
        );
    }

    /// Files removed from the thread, and previews removed or hidden, leave
    /// the thumbnails and the viewer (the GIFs that play follow in
    /// `settle_playing`).
    fn follow_thread(
        &mut self,
        (place, state): (Place, &ServerState),
        pictures: &ShownPictures<'_>,
        commands: &mut Vec<Command>,
    ) {
        if self.thumbnails.is_empty() && self.viewer.is_none() {
            return;
        }
        let gone = self.thumbnails.retain(|picture| pictures.contains(picture));
        commands.extend(
            gone.into_iter()
                .map(|picture| cancel(place, picture, FetchPart::Thumbnail)),
        );
        let Some(viewer) = self.viewer.as_mut() else {
            return;
        };
        let messages = state.messages(place.1);
        let message = messages.iter().find(|message| message.id == viewer.message);
        let shown =
            message.map(|message| viewer_pictures(message, viewer.current(), pictures.previews));
        let followed = match shown {
            Some(shown) => viewer.follow(shown),
            None => Followed::Gone,
        };
        if followed == Followed::Gone
            && let Some(viewer) = self.viewer.take()
        {
            drop_whole(place, viewer.current().clone(), &viewer.whole, commands);
        }
    }
}

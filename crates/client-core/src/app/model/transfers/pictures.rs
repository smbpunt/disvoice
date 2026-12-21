//! Pictures of the displayed thread (F240 to F242, F244, F273, F386):
//! thumbnails, of the attached images and of the link previews shown,
//! fetched when their message nears the visible zone, the whole GIFs that
//! play (`thread_gifs`), the whole image of the viewer (dropped when it
//! closes). Everything goes
//! through the transfers of the engine (4 at once per server), and nothing
//! is fetched without a live file session.

use disvoice_protocol::{Attachment, ChatMessage, FileId, FileKind, ImageFormat, MessageId};

use super::preview_pictures::{ShownPreviews, preview_shown, viewer_pictures};
use super::viewer::{Followed, Viewer, Whole};
use crate::app::command::Command;
use crate::app::intent::PictureIntent;
use crate::app::model::AppModel;
use crate::app::states::ServerStates;
use crate::files::display::PictureUse;
use crate::files::picture_id::PictureId;
use crate::files::thumbnails::{Place, Thumbnails};
use crate::state::ServerState;

/// Largest picture held whole in memory to be shown (viewer, hovered
/// GIF); a larger one can still be saved.
pub(crate) const MAX_SHOWN_BYTES: u64 = 32 * 1024 * 1024;

/// What is fetched of a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum FetchPart {
    /// Its thumbnail, at most `MAX_THUMBNAIL_BYTES`.
    Thumbnail,
    /// The whole file, of its announced size.
    Whole,
}

/// A picture to fetch into memory, for the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FetchOrder {
    pub(crate) place: Place,
    pub(crate) picture: PictureId,
    pub(crate) part: FetchPart,
    /// Exact size of the whole file, the most a picture of a preview may
    /// weigh; unused for a thumbnail.
    pub(crate) size: u64,
}

/// Pictures of the displayed thread.
#[derive(Debug, Clone, Default)]
pub(crate) struct Pictures {
    pub(crate) thumbnails: Thumbnails,
    /// The GIF under the pointer, told once the pointer stayed on it.
    pub(crate) hovered: Option<FileId>,
    /// The GIFs animated in the thread, with their whole bytes (F241,
    /// F273).
    pub(crate) playing: Vec<(FileId, Whole)>,
    pub(crate) viewer: Option<Viewer>,
    /// Was the server of the thread online at the last settle?
    online: bool,
}

/// Image `file` among the loaded messages of `channel`, with its message.
pub(super) fn find_image(
    state: &ServerState,
    place: Place,
    file: FileId,
) -> Option<(MessageId, Attachment)> {
    state.messages(place.1).into_iter().find_map(|message| {
        let attachment = images(message).find(|attachment| attachment.id == file)?;
        Some((message.id, attachment.clone()))
    })
}

/// Is `picture` among the loaded messages of `place`, shown? A picture of
/// a preview hidden is not.
fn present(
    picture: &PictureId,
    place: Place,
    (state, previews): (&ServerState, &ShownPreviews<'_>),
) -> bool {
    match picture {
        PictureId::File(file) => find_image(state, place, *file).is_some(),
        PictureId::Preview(id) => preview_shown(previews, id),
    }
}

/// Images of a message, in their order.
pub(super) fn images(message: &ChatMessage) -> impl Iterator<Item = &Attachment> {
    message
        .content
        .attachments()
        .iter()
        .filter(|attachment| is_image(attachment))
}

fn is_image(attachment: &Attachment) -> bool {
    match attachment.kind {
        FileKind::Image { .. } => true,
        FileKind::File => false,
    }
}

/// Is this attachment an animated picture (a GIF)?
pub(crate) fn is_gif(attachment: &Attachment) -> bool {
    match attachment.kind {
        FileKind::Image { format, .. } => format == ImageFormat::Gif,
        FileKind::File => false,
    }
}

pub(super) fn fetch(place: Place, picture: PictureId, part: FetchPart, size: u64) -> Command {
    Command::Fetch(Box::new(FetchOrder {
        place,
        picture,
        part,
        size,
    }))
}

pub(super) fn cancel(place: Place, picture: PictureId, part: FetchPart) -> Command {
    Command::CancelFetch {
        server: place.0,
        picture,
        part,
    }
}

/// Does this GIF play in the thread, by its announced sides (F241)? A
/// larger one stays still there: nothing is fetched under the pointer,
/// the viewer plays it.
pub(crate) fn plays_in_thread(attachment: &Attachment) -> bool {
    match attachment.kind {
        FileKind::Image {
            format: ImageFormat::Gif,
            width,
            height,
        } => PictureUse::Thumbnail.plays(width.get(), height.get()),
        FileKind::Image { .. } | FileKind::File => false,
    }
}

/// Can `attachment` be shown whole for `usage`, by its announced size and
/// sides? Nothing larger is fetched.
fn shown_whole(attachment: &Attachment, usage: PictureUse) -> bool {
    let fits = match attachment.kind {
        FileKind::Image {
            format: ImageFormat::Gif,
            width,
            height,
        } => usage.plays(width.get(), height.get()),
        FileKind::Image { width, height, .. } => usage.holds(width.get(), height.get()),
        FileKind::File => false,
    };
    fits && attachment.size.get() <= MAX_SHOWN_BYTES
}

/// The whole bytes of `attachment` for `usage`, fetched unless too large.
pub(super) fn start_whole(
    place: Place,
    attachment: &Attachment,
    usage: PictureUse,
    commands: &mut Vec<Command>,
) -> Whole {
    let size = attachment.size.get();
    if !shown_whole(attachment, usage) {
        return Whole::TooLarge;
    }
    commands.push(fetch(place, attachment.id.into(), FetchPart::Whole, size));
    Whole::Loading
}

/// A whole fetch no longer wanted is cancelled.
pub(super) fn drop_whole(
    place: Place,
    picture: PictureId,
    whole: &Whole,
    commands: &mut Vec<Command>,
) {
    match whole {
        Whole::Loading => commands.push(cancel(place, picture, FetchPart::Whole)),
        Whole::Ready(_) | Whole::Failed | Whole::TooLarge => {}
    }
}

impl AppModel {
    pub(crate) fn picture_intent(
        &mut self,
        intent: PictureIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if let PictureIntent::SaveAs {
            server,
            channel,
            file,
            path,
        } = intent
        {
            return self.save_picture_as((server, channel), file, path, states);
        }
        let Some(place) = self.current() else {
            return Vec::new();
        };
        let Some(state) = states.state(place.0) else {
            return Vec::new();
        };
        match intent {
            PictureIntent::Near(files) => self.near(place, &files),
            PictureIntent::Rows { channel, rows } => {
                self.rows_drawn(place, channel, rows);
                Vec::new()
            }
            PictureIntent::Hover(file) => self.hover(file),
            PictureIntent::Unhover(file) => self.unhover(file),
            PictureIntent::Open { message, file } => self.open_viewer(place, state, message, file),
            PictureIntent::OpenPreview(message) => self.open_preview_viewer(place, state, message),
            PictureIntent::Step(step) => self.step_viewer(place, state, step),
            PictureIntent::Close => self.close_viewer(),
            // Handled above, with the thread the dialog was opened for.
            PictureIntent::SaveAs { .. } => Vec::new(),
        }
    }

    /// Pictures near the visible zone (F240): their thumbnails are
    /// fetched by the next settle, and the GIFs among them may play. The
    /// GIF under the pointer stops once the thread no longer draws it
    /// (scrolled away, F241).
    fn near(&mut self, place: Place, near: &[PictureId]) -> Vec<Command> {
        let pictures = &mut self.files.pictures;
        pictures.thumbnails.near(place, near);
        pictures
            .hovered
            .take_if(|at| !near.contains(&PictureId::File(*at)));
        Vec::new()
    }

    /// The bytes of a picture arrived.
    pub(crate) fn picture_fetched(
        &mut self,
        place: Place,
        picture: PictureId,
        part: FetchPart,
        bytes: std::sync::Arc<[u8]>,
    ) {
        self.picture_outcome(place, picture, part, Whole::Ready(bytes));
    }

    /// A picture could not be fetched: a thumbnail is not asked for again
    /// before the next session; the viewer says it.
    pub(crate) fn picture_failed(&mut self, place: Place, picture: PictureId, part: FetchPart) {
        self.picture_outcome(place, picture, part, Whole::Failed);
    }

    fn picture_outcome(
        &mut self,
        place: Place,
        picture: PictureId,
        part: FetchPart,
        outcome: Whole,
    ) {
        let current = self.current() == Some(place);
        let pictures = &mut self.files.pictures;
        if part == FetchPart::Thumbnail {
            match outcome {
                Whole::Ready(bytes) => pictures.thumbnails.arrived(place, &picture, bytes),
                Whole::Loading | Whole::Failed | Whole::TooLarge => {
                    pictures.thumbnails.failed(place, &picture);
                }
            }
            return;
        }
        if !current {
            return;
        }
        if let Some(file) = picture.file() {
            pictures.playing_outcome(file, &outcome);
        }
        if let Some(viewer) = pictures.viewer.as_mut()
            && *viewer.current() == picture
            && viewer.whole == Whole::Loading
        {
            viewer.whole = outcome;
        }
    }

    /// After each intent and event: the pictures follow the displayed
    /// thread. Another thread drops everything (fetches cancelled); a file
    /// removed (edit, cleanup, reset, new session) leaves; the pictures
    /// near the visible zone that are loaded and not yet asked for are
    /// fetched, so a reloaded thread asks again for what it shows; a new
    /// session may ask again for the thumbnails that failed. A preview
    /// hidden (spoiler, setting, feature disabled: F393, F396) counts as
    /// absent: nothing of it is fetched, and what was on its way stops.
    pub(crate) fn settle_pictures(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let place = self.current();
        let mut commands = Vec::new();
        let pictures = &mut self.files.pictures;
        if let Some(former) = pictures.thumbnails.place()
            && Some(former) != place
        {
            let asked = pictures.thumbnails.follow(place);
            commands.extend(
                asked
                    .into_iter()
                    .map(|picture| cancel(former, picture, FetchPart::Thumbnail)),
            );
            pictures.stop_playing(former, &mut commands);
            if let Some(viewer) = pictures.viewer.take() {
                drop_whole(
                    former,
                    viewer.current().clone(),
                    &viewer.whole,
                    &mut commands,
                );
            }
        }
        let Some(place) = place else {
            return commands;
        };
        let online = self.slot(place.0).is_some_and(|slot| slot.is_online());
        let pictures = &mut self.files.pictures;
        if online && !pictures.online {
            pictures.thumbnails.renewed(place.0);
        }
        pictures.online = online;
        let Some(state) = states.state(place.0) else {
            return commands;
        };
        // The texts were parsed before the last screen, which drew what
        // `near` says: a preview the thread drew is decided here the same.
        let previews = self.shown_previews(state, place);
        let pictures = &mut self.files.pictures;
        pictures.follow_thread(place, (state, &previews), &mut commands);
        self.settle_playing(place, state, online, &mut commands);
        if online {
            let pictures = &mut self.files.pictures;
            pictures.fetch_near(place, (state, &previews), &mut commands);
        }
        commands
    }
}

impl Pictures {
    /// The thumbnails near the visible zone, present and not yet asked
    /// for, are fetched.
    fn fetch_near(
        &mut self,
        place: Place,
        (state, previews): (&ServerState, &ShownPreviews<'_>),
        commands: &mut Vec<Command>,
    ) {
        let present = |picture: &PictureId| present(picture, place, (state, previews));
        let fetched = self.thumbnails.refresh(place, present);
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
        place: Place,
        (state, previews): (&ServerState, &ShownPreviews<'_>),
        commands: &mut Vec<Command>,
    ) {
        if self.thumbnails.is_empty() && self.viewer.is_none() {
            return;
        }
        let messages = state.messages(place.1);
        let present = |picture: &PictureId| present(picture, place, (state, previews));
        let gone = self.thumbnails.retain(present);
        commands.extend(
            gone.into_iter()
                .map(|picture| cancel(place, picture, FetchPart::Thumbnail)),
        );
        let Some(viewer) = self.viewer.as_mut() else {
            return;
        };
        let message = messages.iter().find(|message| message.id == viewer.message);
        let shown = message.map(|message| viewer_pictures(message, viewer.current(), previews));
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

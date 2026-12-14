//! Pictures of the displayed thread (F240 to F242, F244): thumbnails
//! fetched when their message nears the visible zone, the whole GIF under
//! the pointer (one at a time, dropped when the pointer leaves), the
//! whole image of the viewer (dropped when it closes). Everything goes
//! through the transfers of the engine (4 at once per server), and nothing
//! is fetched without a live file session.

use disvoice_protocol::{Attachment, ChatMessage, FileId, FileKind, ImageFormat, MessageId};

use super::viewer::{Followed, Viewer, Whole};
use crate::app::command::Command;
use crate::app::intent::PictureIntent;
use crate::app::model::AppModel;
use crate::app::states::ServerStates;
use crate::files::display::PictureUse;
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
    pub(crate) file: FileId,
    pub(crate) part: FetchPart,
    /// Exact size of the whole file; unused for a thumbnail.
    pub(crate) size: u64,
}

/// Pictures of the displayed thread.
#[derive(Debug, Clone, Default)]
pub(crate) struct Pictures {
    pub(crate) thumbnails: Thumbnails,
    /// The GIF animated in the thread, under the pointer (F241).
    pub(crate) hovered: Option<(FileId, Whole)>,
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

fn fetch(place: Place, file: FileId, part: FetchPart, size: u64) -> Command {
    Command::Fetch(Box::new(FetchOrder {
        place,
        file,
        part,
        size,
    }))
}

pub(super) fn cancel(place: Place, file: FileId, part: FetchPart) -> Command {
    Command::CancelFetch {
        server: place.0,
        file,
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
    commands.push(fetch(place, attachment.id, FetchPart::Whole, size));
    Whole::Loading
}

/// A whole fetch no longer wanted is cancelled.
pub(super) fn drop_whole(place: Place, file: FileId, whole: &Whole, commands: &mut Vec<Command>) {
    match whole {
        Whole::Loading => commands.push(cancel(place, file, FetchPart::Whole)),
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
            PictureIntent::Hover(file) => self.hover(place, state, Some(file)),
            PictureIntent::Unhover(file) => self.unhover(place, file),
            PictureIntent::Open { message, file } => self.open_viewer(place, state, message, file),
            PictureIntent::Step(step) => self.step_viewer(place, state, step),
            PictureIntent::Close => self.close_viewer(),
            // Handled above, with the thread the dialog was opened for.
            PictureIntent::SaveAs { .. } => Vec::new(),
        }
    }

    /// Pictures near the visible zone (F240): their thumbnails are
    /// fetched by the next settle. The animated GIF stops once the thread
    /// no longer draws it (scrolled away, F241).
    fn near(&mut self, place: Place, files: &[FileId]) -> Vec<Command> {
        let pictures = &mut self.files.pictures;
        pictures.thumbnails.near(place, files);
        let mut commands = Vec::new();
        if let Some((left, whole)) = pictures.hovered.take_if(|(at, _)| !files.contains(at)) {
            drop_whole(place, left, &whole, &mut commands);
        }
        commands
    }

    /// The pointer enters a GIF of the thread, or leaves it: only one is
    /// animated, its bytes dropped when the pointer leaves (F241). A GIF
    /// too large to play in the thread stays still. Nothing plays under
    /// the viewer: a hover told late (its delay ran while the viewer
    /// opened) would fetch the viewer's file under the same transfer, and
    /// its leave would cancel the viewer's.
    pub(super) fn hover(
        &mut self,
        place: Place,
        state: &ServerState,
        file: Option<FileId>,
    ) -> Vec<Command> {
        // Only one GIF plays, thread and "GIF" tab together.
        let tab = self.files.gifs.picker_shown();
        let pictures = &mut self.files.pictures;
        if file.is_some() && (pictures.viewer.is_some() || tab) {
            return Vec::new();
        }
        if pictures.hovered.as_ref().map(|(at, _)| *at) == file {
            return Vec::new();
        }
        let mut commands = Vec::new();
        if let Some((left, whole)) = pictures.hovered.take() {
            drop_whole(place, left, &whole, &mut commands);
        }
        let gif = file
            .and_then(|file| find_image(state, place, file))
            .filter(|(_, attachment)| plays_in_thread(attachment));
        if let Some((_, attachment)) = gif {
            let whole = start_whole(place, &attachment, PictureUse::Thumbnail, &mut commands);
            pictures.hovered = Some((attachment.id, whole));
        }
        commands
    }

    /// The GIF of the thread under the pointer stops: the "GIF" tab of the
    /// picker is shown, and only one GIF plays.
    pub(crate) fn stop_thread_gif(&mut self) -> Vec<Command> {
        let mut commands = Vec::new();
        if let Some(place) = self.current()
            && let Some((left, whole)) = self.files.pictures.hovered.take()
        {
            drop_whole(place, left, &whole, &mut commands);
        }
        commands
    }

    /// The pointer left `file`: if it is the animated GIF, it stops (a
    /// late leave of another GIF changes nothing).
    fn unhover(&mut self, place: Place, file: FileId) -> Vec<Command> {
        let mut commands = Vec::new();
        let hovered = &mut self.files.pictures.hovered;
        if let Some((left, whole)) = hovered.take_if(|(at, _)| *at == file) {
            drop_whole(place, left, &whole, &mut commands);
        }
        commands
    }

    /// The bytes of a picture arrived.
    pub(crate) fn picture_fetched(
        &mut self,
        place: Place,
        file: FileId,
        part: FetchPart,
        bytes: std::sync::Arc<[u8]>,
    ) {
        self.picture_outcome(place, file, part, Whole::Ready(bytes));
    }

    /// A picture could not be fetched: a thumbnail is not asked for again
    /// before the next session; the viewer says it.
    pub(crate) fn picture_failed(&mut self, place: Place, file: FileId, part: FetchPart) {
        self.picture_outcome(place, file, part, Whole::Failed);
    }

    fn picture_outcome(&mut self, place: Place, file: FileId, part: FetchPart, outcome: Whole) {
        let current = self.current() == Some(place);
        let pictures = &mut self.files.pictures;
        if part == FetchPart::Thumbnail {
            match outcome {
                Whole::Ready(bytes) => pictures.thumbnails.arrived(place, file, bytes),
                Whole::Loading | Whole::Failed | Whole::TooLarge => {
                    pictures.thumbnails.failed(place, file);
                }
            }
            return;
        }
        if !current {
            return;
        }
        let awaiting = |whole: &Whole| *whole == Whole::Loading;
        if let Some((at, whole)) = pictures.hovered.as_mut()
            && *at == file
            && awaiting(whole)
        {
            *whole = outcome.clone();
        }
        if let Some(viewer) = pictures.viewer.as_mut()
            && viewer.current() == file
            && awaiting(&viewer.whole)
        {
            viewer.whole = outcome;
        }
    }

    /// After each intent and event: the pictures follow the displayed
    /// thread. Another thread drops everything (fetches cancelled); a file
    /// removed (edit, cleanup, reset, new session) leaves; the pictures
    /// near the visible zone that are loaded and not yet asked for are
    /// fetched, so a reloaded thread asks again for what it shows; a new
    /// session may ask again for the thumbnails that failed.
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
                    .map(|file| cancel(former, file, FetchPart::Thumbnail)),
            );
            if let Some((file, whole)) = pictures.hovered.take() {
                drop_whole(former, file, &whole, &mut commands);
            }
            if let Some(viewer) = pictures.viewer.take() {
                drop_whole(former, viewer.current(), &viewer.whole, &mut commands);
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
        pictures.follow_thread(place, state, &mut commands);
        if online {
            let present = |file| find_image(state, place, file).is_some();
            let fetched = pictures.thumbnails.refresh(place, present);
            commands.extend(
                fetched
                    .into_iter()
                    .map(|file| fetch(place, file, FetchPart::Thumbnail, 0)),
            );
        }
        commands
    }
}

impl Pictures {
    /// Files removed from the thread leave the thumbnails, the hovered GIF
    /// and the viewer.
    fn follow_thread(&mut self, place: Place, state: &ServerState, commands: &mut Vec<Command>) {
        if self.thumbnails.is_empty() && self.hovered.is_none() && self.viewer.is_none() {
            return;
        }
        let messages = state.messages(place.1);
        let present = |file: FileId| {
            messages
                .iter()
                .any(|message| images(message).any(|attachment| attachment.id == file))
        };
        let gone = self.thumbnails.retain(present);
        commands.extend(
            gone.into_iter()
                .map(|file| cancel(place, file, FetchPart::Thumbnail)),
        );
        if let Some((file, whole)) = self.hovered.take_if(|(file, _)| !present(*file)) {
            drop_whole(place, file, &whole, commands);
        }
        let Some(viewer) = self.viewer.as_mut() else {
            return;
        };
        let message = messages.iter().find(|message| message.id == viewer.message);
        let files = message.map(|message| images(message).map(|attachment| attachment.id));
        let followed = match files {
            Some(files) => viewer.follow(files.collect()),
            None => Followed::Gone,
        };
        if followed == Followed::Gone
            && let Some(viewer) = self.viewer.take()
        {
            drop_whole(place, viewer.current(), &viewer.whole, commands);
        }
    }
}

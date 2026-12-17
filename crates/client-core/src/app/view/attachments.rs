//! Files of a message in the thread (F240 to F243, F246): its images as
//! thumbnails in a row, in the box their announced dimensions reserve
//! (bounded), then its other files as cards; and the image viewer. A
//! channel without formatting shows them the same way.

use std::path::PathBuf;
use std::sync::Arc;

use disvoice_protocol::{Attachment, ChannelId, ChatMessage, FileId, FileKind, MessageId};

use super::super::intent::{FilesIntent, Intent, PictureIntent, ViewerStep};
use super::super::model::AppModel;
use super::super::model::transfers::downloads::DownloadState;
use super::super::model::transfers::pictures::{is_gif, plays_in_thread};
use super::super::model::transfers::viewer::{Viewer, Whole};
use super::transfers::{DownloadStage, DownloadView, MessageFileView, download_view};
use crate::files::display::thumbnail_box;
use crate::files::name::safe_file_name;
use crate::files::thumbnails::{Loaded, Place};
use crate::i18n::{Lang, PictureLabel, TransferLabel, file_size, picture_position};
use crate::servers::ServerId;
use crate::state::ServerState;

/// Files of a message, as the thread shows them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AttachmentsView {
    /// Its images, in their order, in a row that wraps (F240).
    pub pictures: Vec<PictureView>,
    /// Its other files, as cards (F243).
    pub cards: Vec<MessageFileView>,
}

/// Still or animated picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// PNG, JPEG, WebP.
    Still,
    /// GIF: its fixed thumbnail in the thread, animated under the pointer
    /// and in the viewer (F241).
    Animated,
}

/// What the thread can draw of a thumbnail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThumbnailView {
    /// Not there yet: its box stays empty.
    Waiting,
    /// Its encoded bytes, decoded by the interface's picture cache.
    Ready(Arc<[u8]>),
    /// Could not be fetched: its name and "Picture unavailable".
    Missing(String),
}

/// An image of a message, in the thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureView {
    /// Server of the file: file numbers are its own.
    pub server: ServerId,
    /// The file; with the server, the key of its pictures in the cache.
    pub file: FileId,
    /// Name given by the sender: a tooltip, never a path.
    pub name: String,
    /// Box reserved in the thread, in points, from the announced
    /// dimensions, bounded (F240).
    pub width: u32,
    /// See `width`.
    pub height: u32,
    /// Still or GIF.
    pub motion: Motion,
    /// The thumbnail.
    pub thumbnail: ThumbnailView,
    /// The whole GIF while it is animated under the pointer (F241).
    pub animation: Option<Arc<[u8]>>,
    /// Click: the viewer opens on it (F242).
    pub open: Intent,
}

/// The image viewer (F242).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageViewerView {
    /// Server of the image.
    pub server: ServerId,
    /// Thread of the image: with `server`, where "Save as" finds it.
    pub channel: ChannelId,
    /// The image shown.
    pub file: FileId,
    /// Its name.
    pub name: String,
    /// Its width and height in pixels, as announced: where it is drawn
    /// until the decoded image gives its own.
    pub size: (u64, u64),
    /// Still or GIF (animated here).
    pub motion: Motion,
    /// Its whole bytes, or what to say instead.
    pub picture: WholeView,
    /// "2 / 3" when the message has several images.
    pub position: Option<String>,
    /// Arrow to the image before, if any.
    pub previous: Option<Intent>,
    /// Arrow to the image after, if any.
    pub next: Option<Intent>,
    /// "Save as…".
    pub save_as: String,
    /// Name the save dialog suggests: the received name made safe.
    pub save_name: String,
    /// Folder the save dialog opens in: the download folder.
    pub save_folder: Option<PathBuf>,
    /// Its download, once "Save as" chose a path.
    pub saving: Option<DownloadView>,
    /// Tooltips of the arrows and of the close button.
    pub previous_label: String,
    /// See `previous_label`.
    pub next_label: String,
    /// See `previous_label`.
    pub close_label: String,
}

/// The whole image of the viewer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WholeView {
    /// On its way: "Loading…".
    Loading(String),
    /// Its encoded bytes.
    Ready(Arc<[u8]>),
    /// Not shown, and why.
    Unavailable(String),
}

/// Files of `message`, in the thread of `place`.
pub(super) fn attachments(
    model: &AppModel,
    place: Place,
    message: &ChatMessage,
) -> AttachmentsView {
    let lang = model.lang();
    let mut view = AttachmentsView::default();
    for attachment in message.content.attachments() {
        match attachment.kind {
            FileKind::Image { width, height, .. } => {
                let size = (width.get(), height.get());
                view.pictures
                    .push(picture(model, place.0, message.id, attachment, size, lang));
            }
            FileKind::File => view
                .cards
                .push(card(model, place.0, message.id, attachment)),
        }
    }
    view
}

fn picture(
    model: &AppModel,
    server: ServerId,
    message: MessageId,
    attachment: &Attachment,
    (width, height): (u64, u64),
    lang: Lang,
) -> PictureView {
    let pictures = &model.files.pictures;
    let (width, height) = thumbnail_box(width, height);
    let thumbnail = match pictures.thumbnails.get(attachment.id) {
        Loaded::Waiting => ThumbnailView::Waiting,
        Loaded::Ready(bytes) => ThumbnailView::Ready(Arc::clone(bytes)),
        Loaded::Missing => ThumbnailView::Missing(PictureLabel::Unavailable.text(lang).to_owned()),
    };
    let animation = pictures
        .playing
        .iter()
        .find_map(|(file, whole)| match whole {
            Whole::Ready(bytes) if *file == attachment.id => Some(Arc::clone(bytes)),
            Whole::Ready(_) | Whole::Loading | Whole::Failed | Whole::TooLarge => None,
        });
    PictureView {
        server,
        file: attachment.id,
        name: attachment.name.to_string(),
        width,
        height,
        motion: thread_motion(attachment),
        thumbnail,
        animation,
        open: Intent::Files(FilesIntent::Pictures(PictureIntent::Open {
            message,
            file: attachment.id,
        })),
    }
}

/// In the thread: animated only if it plays there (F241).
fn thread_motion(attachment: &Attachment) -> Motion {
    if plays_in_thread(attachment) {
        Motion::Animated
    } else {
        Motion::Still
    }
}

fn motion(attachment: &Attachment) -> Motion {
    if is_gif(attachment) {
        Motion::Animated
    } else {
        Motion::Still
    }
}

fn card(
    model: &AppModel,
    server: ServerId,
    message: MessageId,
    attachment: &Attachment,
) -> MessageFileView {
    let lang = model.lang();
    let download = model.files.downloads.of(server, attachment.id);
    MessageFileView {
        message,
        file: attachment.id,
        name: attachment.name.to_string(),
        size: file_size(attachment.size.get(), lang),
        download: download.map(|state| download_view(state, lang)),
        reveal: match download {
            Some(DownloadState::Done(_)) => Some(TransferLabel::Reveal.text(lang).to_owned()),
            Some(DownloadState::Running { .. } | DownloadState::Failed) | None => None,
        },
    }
}

/// The viewer, if it is open on an image of the thread of `place`.
pub(super) fn viewer(
    model: &AppModel,
    state: &ServerState,
    place: Place,
) -> Option<ImageViewerView> {
    let viewer = model.files.pictures.viewer.as_ref()?;
    let attachment = state
        .messages(place.1)
        .into_iter()
        .find(|message| message.id == viewer.message)?
        .content
        .attachments()
        .iter()
        .find(|attachment| attachment.id == viewer.current())?
        .clone();
    let lang = model.lang();
    Some(ImageViewerView {
        server: place.0,
        channel: place.1,
        file: attachment.id,
        name: attachment.name.to_string(),
        size: match attachment.kind {
            FileKind::Image { width, height, .. } => (width.get(), height.get()),
            FileKind::File => (0, 0),
        },
        motion: motion(&attachment),
        picture: whole(&viewer.whole, lang),
        position: position(viewer),
        previous: step(viewer, ViewerStep::Previous),
        next: step(viewer, ViewerStep::Next),
        save_as: PictureLabel::SaveAs.text(lang).to_owned(),
        save_name: safe_file_name(attachment.name.as_str()),
        save_folder: model.download_folder(),
        // After a failure the banner says why: nothing stays in the bar.
        saving: model
            .files
            .downloads
            .of(place.0, attachment.id)
            .map(|state| download_view(state, lang))
            .filter(|saving| saving.stage != DownloadStage::Failed),
        previous_label: PictureLabel::Previous.text(lang).to_owned(),
        next_label: PictureLabel::Next.text(lang).to_owned(),
        close_label: PictureLabel::Close.text(lang).to_owned(),
    })
}

fn whole(whole: &Whole, lang: Lang) -> WholeView {
    match whole {
        Whole::Loading => WholeView::Loading(PictureLabel::Loading.text(lang).to_owned()),
        Whole::Ready(bytes) => WholeView::Ready(Arc::clone(bytes)),
        Whole::Failed => WholeView::Unavailable(PictureLabel::Unavailable.text(lang).to_owned()),
        Whole::TooLarge => WholeView::Unavailable(PictureLabel::TooLarge.text(lang).to_owned()),
    }
}

fn position(viewer: &Viewer) -> Option<String> {
    let (index, count) = viewer.position();
    (count > 1).then(|| picture_position(index, count))
}

fn step(viewer: &Viewer, step: ViewerStep) -> Option<Intent> {
    viewer
        .can(step)
        .then_some(Intent::Files(FilesIntent::Pictures(PictureIntent::Step(
            step,
        ))))
}

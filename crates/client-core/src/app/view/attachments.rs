//! Files of a message in the thread (F240 to F243, F246): its images as
//! thumbnails in a row, in the box their announced dimensions reserve
//! (bounded), then its other files as cards. A channel without formatting
//! shows them the same way. The image of a direct link (F386) is drawn as
//! one of them (`link_preview`).

use std::sync::Arc;

use disvoice_protocol::{Attachment, ChatMessage, FileKind, MessageId};

use super::super::intent::{FilesIntent, Intent, PictureIntent};
use super::super::model::AppModel;
use super::super::model::transfers::downloads::DownloadState;
use super::super::model::transfers::pictures::{is_gif, plays_in_thread};
use super::super::model::transfers::viewer::Whole;
use super::transfers::{MessageFileView, download_view};
use crate::files::display::thumbnail_box;
use crate::files::picture_id::PictureId;
use crate::files::thumbnails::{Loaded, Place};
use crate::i18n::{Lang, PictureLabel, TransferLabel, file_size};
use crate::servers::ServerId;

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

/// An image of a message, in the thread: an attached image, or the image
/// of a direct link (F386).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureView {
    /// Server of the picture: identifiers are its own.
    pub server: ServerId,
    /// The picture; with the server, the key of its pictures in the cache.
    pub picture: PictureId,
    /// Name given by the sender, or the domain of a direct link: a
    /// tooltip, never a path.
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
    let thumbnail = thumbnail_view(model, &attachment.id.into(), lang);
    let animation = pictures
        .playing
        .iter()
        .find_map(|(file, whole)| match whole {
            Whole::Ready(bytes) if *file == attachment.id => Some(Arc::clone(bytes)),
            Whole::Ready(_) | Whole::Loading | Whole::Failed | Whole::TooLarge => None,
        });
    PictureView {
        server,
        picture: attachment.id.into(),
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

/// What the thread can draw of the thumbnail of `picture`.
pub(super) fn thumbnail_view(model: &AppModel, picture: &PictureId, lang: Lang) -> ThumbnailView {
    match model.files.pictures.thumbnails.get(picture) {
        Loaded::Waiting => ThumbnailView::Waiting,
        Loaded::Ready(bytes) => ThumbnailView::Ready(Arc::clone(bytes)),
        Loaded::Missing => ThumbnailView::Missing(PictureLabel::Unavailable.text(lang).to_owned()),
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

/// In the viewer: a GIF plays (F241).
pub(super) fn motion(attachment: &Attachment) -> Motion {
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

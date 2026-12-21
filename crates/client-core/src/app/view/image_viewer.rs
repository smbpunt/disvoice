//! The image viewer (F242): an attached image of the thread, with its
//! arrows and "Save as"; or the image of a direct link (F386), alone,
//! without the actions of an attached file (no "Save as", no file name:
//! the domain of the link instead).

use std::path::PathBuf;
use std::sync::Arc;

use disvoice_protocol::{Attachment, ChannelId, ChatMessage, FileId, FileKind, PreviewContent};

use super::super::intent::{FilesIntent, Intent, PictureIntent, ViewerStep};
use super::super::model::AppModel;
use super::super::model::transfers::viewer::{Viewer, Whole};
use super::attachments::{Motion, motion};
use super::transfers::{DownloadStage, DownloadView, download_view};
use crate::files::name::safe_file_name;
use crate::files::picture_id::PictureId;
use crate::files::thumbnails::Place;
use crate::i18n::{Lang, PictureLabel, picture_position};
use crate::servers::ServerId;
use crate::state::{PlaceInfo, ServerState};

/// The image viewer (F242).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageViewerView {
    /// Server of the image.
    pub server: ServerId,
    /// The image shown; with `server`, the key of its picture in the cache.
    pub shown: PictureId,
    /// Its name, or the domain of a direct link (F418).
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
    /// The actions of an attached file; none for a direct link (F386).
    pub file: Option<ViewerFileView>,
    /// Tooltips of the arrows and of the close button.
    pub previous_label: String,
    /// See `previous_label`.
    pub next_label: String,
    /// See `previous_label`.
    pub close_label: String,
}

/// "Save as" of an attached image, and its download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewerFileView {
    /// Thread of the image: with the server, where "Save as" finds it.
    pub channel: ChannelId,
    /// The file.
    pub file: FileId,
    /// "Save as…".
    pub save_as: String,
    /// Name the save dialog suggests: the received name made safe.
    pub save_name: String,
    /// Folder the save dialog opens in: the download folder.
    pub save_folder: Option<PathBuf>,
    /// Its download, once "Save as" chose a path.
    pub saving: Option<DownloadView>,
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

/// The viewer, if it is open on an image of the thread of `place`.
pub(super) fn viewer(
    model: &AppModel,
    state: &ServerState,
    place: Place,
) -> Option<ImageViewerView> {
    let viewer = model.files.pictures.viewer.as_ref()?;
    let message = state
        .messages(place.1)
        .into_iter()
        .find(|message| message.id == viewer.message)?;
    let lang = model.lang();
    let mut view = match viewer.current() {
        PictureId::File(file) => {
            let attachment = message
                .content
                .attachments()
                .iter()
                .find(|attachment| attachment.id == *file)?;
            of_file(model, place, attachment, lang)
        }
        PictureId::Preview(_) => of_link(model, state, message, place)?,
    };
    view.picture = whole(&viewer.whole, lang);
    view.position = position(viewer);
    view.previous = step(viewer, ViewerStep::Previous);
    view.next = step(viewer, ViewerStep::Next);
    Some(view)
}

/// What the viewer shows of an attached image.
fn of_file(model: &AppModel, place: Place, attachment: &Attachment, lang: Lang) -> ImageViewerView {
    let size = match attachment.kind {
        FileKind::Image { width, height, .. } => (width.get(), height.get()),
        FileKind::File => (0, 0),
    };
    let file = ViewerFileView {
        channel: place.1,
        file: attachment.id,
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
    };
    let name = attachment.name.to_string();
    let mut view = blank(place.0, (attachment.id.into(), name, size), lang);
    view.motion = motion(attachment);
    view.file = Some(file);
    view
}

/// What the viewer shows of the image of a direct link, while its preview
/// shows (F386, F393, F396).
fn of_link(
    model: &AppModel,
    state: &ServerState,
    message: &ChatMessage,
    place: Place,
) -> Option<ImageViewerView> {
    let formatting = state.place(place.1).map(PlaceInfo::formatting)?;
    let preview = model.shown_preview(state, message, (place.0, place.1, formatting))?;
    let PreviewContent::Image { picture, .. } = preview.content() else {
        return None;
    };
    let shown = PictureId::Preview(picture.id.clone());
    let name = preview.host().as_str().to_owned();
    let size = (picture.width.get(), picture.height.get());
    Some(blank(place.0, (shown, name, size), model.lang()))
}

/// A still picture, its name and announced sides, without file actions,
/// loading.
fn blank(
    server: ServerId,
    (shown, name, size): (PictureId, String, (u64, u64)),
    lang: Lang,
) -> ImageViewerView {
    ImageViewerView {
        server,
        shown,
        name,
        size,
        motion: Motion::Still,
        picture: WholeView::Loading(PictureLabel::Loading.text(lang).to_owned()),
        position: None,
        previous: None,
        next: None,
        file: None,
        previous_label: PictureLabel::Previous.text(lang).to_owned(),
        next_label: PictureLabel::Next.text(lang).to_owned(),
        close_label: PictureLabel::Close.text(lang).to_owned(),
    }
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

//! Files of the messages (F234 to F238, F243): attached to the draft of
//! the displayed channel, sent, removed from a message being edited,
//! downloaded.

use std::path::PathBuf;

use disvoice_protocol::{ChannelId, FileId, MessageId};

use crate::files::picture_id::PictureId;
use crate::servers::ServerId;

pub use crate::app::model::transfers::outbox::SendId;
pub use crate::files::attach::Attachable;
pub use crate::state::draft_files::DraftFileId;

/// User action on the files of the messages.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FilesIntent {
    /// "Attach", a drop on the chat or a paste: these files join the
    /// draft of the displayed channel, prepared outside the interface task.
    Attach(Vec<Attachable>),
    /// Button removing this file from the draft.
    Remove(DraftFileId),
    /// "Cancel" of a send in progress: its text and files come back into
    /// the composer (F237).
    CancelSend(SendId),
    /// Removes this file from the message being edited (F238); sent with
    /// the edit.
    RemoveFromMessage(FileId),
    /// Downloads this file of a message of the displayed channel into the
    /// download folder (F243).
    Download(FileId),
    /// Stops this download of the displayed server; its partial file is
    /// removed (F243).
    CancelDownload(FileId),
    /// Shows this downloaded file of the displayed server in the system's
    /// file browser, otherwise its folder (F269). Never opens it.
    Reveal(FileId),
    /// Download folder chosen in the settings (F243); `None`: the
    /// system's Downloads folder.
    SetDownloadFolder(Option<PathBuf>),
    /// "Play GIFs automatically" ticked or unticked in the settings
    /// (F273).
    ToggleGifAutoplay,
    /// "Hide profile pictures" ticked or unticked in the settings (F301).
    ToggleProfilePhotos,
    /// Pictures of the displayed thread (F240 to F242).
    Pictures(PictureIntent),
}

impl super::Intent {
    /// A report of what the screen drew (the thread's position, the
    /// pictures and rows near the visible zone, the GIFs of a list) or of
    /// the window's state (in the foreground or not, F324), of the icon
    /// (in place or not, F350), of the focus that left a field (F376) or of
    /// the size at which a video is drawn (F468), or of what the system
    /// shows of its window (F465),
    /// not a gesture of the user: it closes no
    /// menu and passes every panel.
    pub(crate) fn reports_drawing(&self) -> bool {
        if let Self::Playback(action) = self {
            return action.is_report();
        }
        matches!(
            self,
            Self::ThreadScrolled(_)
                | Self::FieldLeft(_)
                | Self::HoverNotice(_)
                | Self::Desktop(
                    super::DesktopIntent::Foreground(_) | super::DesktopIntent::TrayAvailable(_)
                )
                | Self::Gifs(super::GifIntent::Near(_))
                | Self::Video(super::VideoIntent::Drawn(..) | super::VideoIntent::Window(..))
                | Self::PlacePlayerWindow(_)
                | Self::Files(FilesIntent::Pictures(
                    PictureIntent::Near(_) | PictureIntent::Rows { .. }
                ))
        )
    }
}

/// User action on the pictures of the displayed thread.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PictureIntent {
    /// These pictures (attached images, thumbnails of link previews) are
    /// near the visible zone of the thread: their thumbnails are fetched
    /// if they are not yet (F240, F386).
    Near(Vec<PictureId>),
    /// The thread of `channel` drew the rows of these messages: the
    /// pictures of their authors are fetched first (F300).
    Rows {
        /// Channel of the thread drawn.
        channel: ChannelId,
        /// Messages of the rows drawn.
        rows: Vec<MessageId>,
    },
    /// The pointer entered this GIF of the thread: it is animated (F241).
    Hover(FileId),
    /// The pointer left this GIF: its animation stops, its memory is let
    /// go.
    Unhover(FileId),
    /// Click on a thumbnail: the viewer opens on it (F242).
    Open {
        /// Message of the picture.
        message: MessageId,
        /// The picture clicked.
        file: FileId,
    },
    /// Click on the image of a direct link under this message (F386): the
    /// viewer opens on its display version, without the actions of an
    /// attached file.
    OpenPreview(MessageId),
    /// Arrow of the viewer, or ← →: the other images of the message.
    Step(ViewerStep),
    /// Esc, the close button or a click beside the picture.
    Close,
    /// "Save as": the picture of the viewer goes to this path, chosen in
    /// the system's save dialog (F242), even if the viewer closed or
    /// another thread was opened meanwhile (the dialog is not modal).
    SaveAs {
        /// Server of the picture, when the dialog was opened.
        server: ServerId,
        /// Thread of the picture, when the dialog was opened.
        channel: ChannelId,
        /// The picture the dialog was opened for.
        file: FileId,
        /// The path chosen.
        path: PathBuf,
    },
}

/// Way the viewer moves through the images of its message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ViewerStep {
    /// The image before, if any.
    Previous,
    /// The image after, if any.
    Next,
}

//! The link preview under a message (F384 to F386): a card for a page or a
//! video, the image of a direct link, or nothing when it is hidden (spoiler,
//! "Hide link previews", feature disabled: [`AppModel::shown_preview`]).
//!
//! Every text of a preview is plain text, character for character (F415):
//! none goes through the formatting, the mentions or the emoji codes, and
//! the card holds no link of its own. Its click asks the model to open the
//! address of the message's preview, behind the warning of F387. The host
//! shown is the one the server read in the link (F418), apart from the name
//! the page gives itself.
//!
//! Its pictures are those the model fetched, by their identifiers only, from
//! the server of the message (F388, F427): the thumbnail of a card, in the
//! box its announced sides reserve; the image of a direct link, drawn as an
//! attached image (F240, F386). A hidden preview has none fetched.

use std::sync::Arc;

use disvoice_protocol::{ChatMessage, LinkPreview, PreviewContent, PreviewPicture};

use super::super::intent::{FilesIntent, Intent, LinkPreviewIntent, PictureIntent};
use super::super::model::playback::{Together, shows_a_video};
use super::super::model::{AppModel, Place};
use super::attachments::{Motion, PictureView, thumbnail_view};
use crate::files::display::{card_thumbnail_box, thumbnail_box};
use crate::files::picture_id::PictureId;
use crate::files::thumbnails::Loaded;
use crate::i18n::{Lang, LinkPreviewLabel, PlaybackLabel, PlaybackText};
use crate::servers::ServerId;
use crate::state::ServerState;

/// What shows under a message for its first link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkPreviewView {
    /// A page or a video (F384, F385).
    Card(PreviewCardView),
    /// The image of a direct link (F386), in place of a card.
    Image(PreviewImageView),
}

/// Card of a page or a video. Its texts are drawn as they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewCardView {
    /// Name of the site the page gives (`og:site_name`), or "YouTube".
    pub site: Option<String>,
    /// Title, the one clickable line.
    pub title: String,
    /// Description of a page, three lines at most on screen.
    pub description: Option<String>,
    /// Channel of a video.
    pub author: Option<String>,
    /// Real domain of the link, from the server (F418).
    pub host: String,
    /// Its thumbnail, beside the text; none when the page has none or when
    /// it could not be fetched or decoded.
    pub thumbnail: Option<CardThumbnailView>,
    /// "Watch together", on a video only (F518).
    pub watch: Option<WatchTogetherView>,
    /// Click on the card or its title: the warning (F387).
    pub open: Intent,
    /// Its cross, for its author and for an admin.
    pub remove: Option<PreviewRemoveView>,
}

/// "Watch together" button of the card of a video (F518).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchTogetherView {
    /// Text of the button.
    pub label: String,
    /// What a click does, or why the button is greyed.
    pub action: Result<Intent, String>,
}

/// Cross that removes a preview (F394, F395), drawn when the preview is
/// hovered; its click acts at once and opens nothing else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewRemoveView {
    /// Tooltip of the cross.
    pub label: String,
    /// Click on the cross.
    pub intent: Intent,
}

/// Thumbnail of a card, served by the server of the message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardThumbnailView {
    /// Server of the message: identifiers are its own.
    pub server: ServerId,
    /// The picture; with the server, its key in the picture cache.
    pub picture: PictureId,
    /// Box reserved in the card, in points, from the announced sides, so
    /// that its arrival does not move the reading.
    pub width: u32,
    /// See `width`.
    pub height: u32,
    /// Its encoded bytes, once arrived: the box stays empty until then.
    pub bytes: Option<Arc<[u8]>>,
}

/// Image of a direct link (F386), drawn as an attached image in the box of
/// the thread's images; a click opens the viewer on its display version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewImageView {
    /// The image, as an attached one: its name is the domain of the link.
    pub image: PictureView,
    /// Its cross, for its author and for an admin.
    pub remove: Option<PreviewRemoveView>,
}

/// Preview of a message of the displayed chat, if it shows.
pub(super) fn preview(
    model: &AppModel,
    state: &ServerState,
    message: &ChatMessage,
    (place, together): (Place, Together),
) -> Option<LinkPreviewView> {
    let preview = model.shown_preview(state, message, place)?;
    let remove =
        AppModel::may_remove_preview(state, message).then(|| remove_cross(message, model.lang()));
    let mut shown = view(model, preview, message, (place.0, remove));
    if let LinkPreviewView::Card(card) = &mut shown
        && shows_a_video(preview)
    {
        card.watch = watch(message, together, model.lang());
    }
    Some(shown)
}

/// The button of a video, in this chat (F518).
fn watch(message: &ChatMessage, together: Together, lang: Lang) -> Option<WatchTogetherView> {
    let intent = LinkPreviewIntent::WatchTogether(message.id);
    let action = match together {
        Together::Absent => return None,
        Together::Possible => Ok(Intent::LinkPreview(intent)),
        Together::Refused(why) => Err(PlaybackText::Refused(why).text(lang)),
    };
    Some(WatchTogetherView {
        label: PlaybackLabel::WatchTogether.text(lang).to_owned(),
        action,
    })
}

fn remove_cross(message: &ChatMessage, lang: Lang) -> PreviewRemoveView {
    PreviewRemoveView {
        label: LinkPreviewLabel::Remove.text(lang).to_owned(),
        intent: Intent::LinkPreview(LinkPreviewIntent::Remove(message.id)),
    }
}

fn view(
    model: &AppModel,
    preview: &LinkPreview,
    message: &ChatMessage,
    (server, remove): (ServerId, Option<PreviewRemoveView>),
) -> LinkPreviewView {
    let lang = model.lang();
    let host = preview.host().as_str().to_owned();
    let card_thumbnail = |thumbnail: &Option<PreviewPicture>| {
        thumbnail
            .as_ref()
            .and_then(|thumbnail| card_thumbnail(model, server, thumbnail))
    };
    let open = Intent::LinkPreview(LinkPreviewIntent::Ask(message.id));
    match preview.content() {
        PreviewContent::Page {
            site_name,
            title,
            description,
            thumbnail,
        } => LinkPreviewView::Card(PreviewCardView {
            site: site_name.as_ref().map(|name| name.as_str().to_owned()),
            title: title.as_str().to_owned(),
            description: description.as_ref().map(|line| line.as_str().to_owned()),
            author: None,
            host,
            thumbnail: card_thumbnail(thumbnail),
            watch: None,
            open,
            remove,
        }),
        PreviewContent::Video {
            title,
            author,
            thumbnail,
        } => LinkPreviewView::Card(PreviewCardView {
            site: Some(LinkPreviewLabel::YouTube.text(lang).to_owned()),
            title: title.as_str().to_owned(),
            description: None,
            author: author.as_ref().map(|name| name.as_str().to_owned()),
            host,
            thumbnail: card_thumbnail(thumbnail),
            watch: None,
            open,
            remove,
        }),
        PreviewContent::Image { thumbnail, picture } => {
            let image = direct_image(model, (server, message), host, (thumbnail, picture));
            LinkPreviewView::Image(PreviewImageView { image, remove })
        }
    }
}

/// The image of a direct link, as an attached image: its thumbnail in the
/// box its display version's sides reserve (F240), its domain for a name.
fn direct_image(
    model: &AppModel,
    (server, message): (ServerId, &ChatMessage),
    host: String,
    (thumbnail, picture): (&PreviewPicture, &PreviewPicture),
) -> PictureView {
    let thumbnail = PictureId::Preview(thumbnail.id.clone());
    let (width, height) = thumbnail_box(picture.width.get(), picture.height.get());
    let open = PictureIntent::OpenPreview(message.id);
    PictureView {
        server,
        thumbnail: thumbnail_view(model, &thumbnail, model.lang()),
        picture: thumbnail,
        name: host,
        width,
        height,
        motion: Motion::Still,
        animation: None,
        open: Intent::Files(FilesIntent::Pictures(open)),
    }
}

/// The thumbnail of a card, unless it could not be fetched or decoded.
fn card_thumbnail(
    model: &AppModel,
    server: ServerId,
    thumbnail: &PreviewPicture,
) -> Option<CardThumbnailView> {
    let picture = PictureId::Preview(thumbnail.id.clone());
    let bytes = match model.files.pictures.thumbnails.get(&picture) {
        Loaded::Waiting => None,
        Loaded::Ready(bytes) => Some(Arc::clone(bytes)),
        Loaded::Missing => return None,
    };
    let (width, height) = card_thumbnail_box(thumbnail.width.get(), thumbnail.height.get());
    Some(CardThumbnailView {
        server,
        picture,
        width,
        height,
        bytes,
    })
}

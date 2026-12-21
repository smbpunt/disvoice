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

use disvoice_protocol::{ChatMessage, LinkPreview, PreviewContent, PreviewPicture};

use super::super::intent::{Intent, LinkPreviewIntent};
use super::super::model::{AppModel, Place};
use crate::i18n::{Lang, LinkPreviewLabel};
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
    /// Thumbnail served by the server, to fetch by its identifier only
    /// (T147); none fetched yet.
    pub thumbnail: Option<PreviewPicture>,
    /// Click on the card or its title: the warning (F387).
    pub open: Intent,
}

/// Image of a direct link (F386), to fetch by its identifiers only (T147).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewImageView {
    /// Thumbnail drawn in the thread.
    pub thumbnail: PreviewPicture,
    /// Display version, for the viewer.
    pub picture: PreviewPicture,
}

/// Preview of a message of the displayed chat, if it shows.
pub(super) fn preview(
    model: &AppModel,
    state: &ServerState,
    message: &ChatMessage,
    place: Place,
) -> Option<LinkPreviewView> {
    let preview = model.shown_preview(state, message, place)?;
    Some(view(preview, message, model.lang()))
}

fn view(preview: &LinkPreview, message: &ChatMessage, lang: Lang) -> LinkPreviewView {
    let host = preview.host().as_str().to_owned();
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
            thumbnail: thumbnail.clone(),
            open,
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
            thumbnail: thumbnail.clone(),
            open,
        }),
        PreviewContent::Image { thumbnail, picture } => LinkPreviewView::Image(PreviewImageView {
            thumbnail: thumbnail.clone(),
            picture: picture.clone(),
        }),
    }
}

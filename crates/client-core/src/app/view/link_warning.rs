//! "Open this link in your browser?" with the whole address, "Cancel" and
//! "Open": the warning of the profile links (F295), in the member card,
//! and of the link previews (F387), in a window of its own.

use super::member_card::CardButtonView;
use crate::i18n::{CommonLabel, Lang, LinkPreviewLabel};

use super::super::intent::{Intent, LinkPreviewIntent};
use super::super::modal::PendingLink;

/// The warning before handing an address to the system browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkWarningView {
    /// Question.
    pub question: String,
    /// The whole address, the only one "Open" hands to the browser.
    pub address: String,
    /// "Open": the interface hands `address` to the browser, then sends
    /// this action.
    pub open: CardButtonView,
    /// "Cancel".
    pub cancel: CardButtonView,
}

/// Warning of a preview (F387): its normalized address, as the server
/// gave it (F417); "Cancel" is Escape's action.
pub(super) fn preview_warning(link: &PendingLink, lang: Lang) -> LinkWarningView {
    LinkWarningView {
        question: LinkPreviewLabel::OpenQuestion.text(lang).to_owned(),
        address: link.address.as_str().to_owned(),
        open: CardButtonView {
            label: LinkPreviewLabel::Open.text(lang).to_owned(),
            intent: Intent::LinkPreview(LinkPreviewIntent::Opened),
        },
        cancel: CardButtonView {
            label: CommonLabel::Cancel.text(lang).to_owned(),
            intent: Intent::Cancel,
        },
    }
}

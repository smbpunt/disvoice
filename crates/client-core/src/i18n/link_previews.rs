//! Link previews (F384 to F396), in French and in English: the box of the
//! "Appearance" tab, the label of a video card and the warning before
//! opening a link, which is the one of the profile links (F295, F387).

use super::{Lang, MemberCardLabel};

/// Text of the link previews, without a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkPreviewLabel {
    /// Box of the "Appearance" tab (F396).
    Hide,
    /// Name shown on the card of a video (F385).
    YouTube,
    /// Question of the warning (F387).
    OpenQuestion,
    /// Button of the warning that opens the link.
    Open,
}

impl LinkPreviewLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::Hide, Lang::Fr) => "Masquer les aperçus de liens",
            (Self::Hide, Lang::En) => "Hide link previews",
            (Self::YouTube, _) => "YouTube",
            (Self::OpenQuestion, _) => MemberCardLabel::OpenLinkQuestion.text(lang),
            (Self::Open, _) => MemberCardLabel::Open.text(lang),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_warning_is_the_one_of_the_profile_links() {
        assert_eq!(
            LinkPreviewLabel::OpenQuestion.text(Lang::Fr),
            "Ouvrir ce lien dans votre navigateur ?"
        );
        assert_eq!(
            LinkPreviewLabel::OpenQuestion.text(Lang::En),
            "Open this link in your browser?"
        );
        assert_eq!(LinkPreviewLabel::Open.text(Lang::Fr), "Ouvrir");
        assert_eq!(
            LinkPreviewLabel::Hide.text(Lang::Fr),
            "Masquer les aperçus de liens"
        );
        assert_eq!(LinkPreviewLabel::Hide.text(Lang::En), "Hide link previews");
    }
}

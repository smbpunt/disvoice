//! Pictures of the thread and the image viewer (F240 to F242), and the
//! setting of the profile pictures (F301), in French
//! and in English.

use super::Lang;

/// Label of the pictures and of the viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureLabel {
    /// A thumbnail that could not be fetched.
    Unavailable,
    /// The whole image on its way, in the viewer.
    Loading,
    /// An image too large to be shown; it can still be saved.
    TooLarge,
    /// "Save as" of the viewer (F242).
    SaveAs,
    /// Arrow to the image before.
    Previous,
    /// Arrow to the image after.
    Next,
    /// Closes the viewer.
    Close,
    /// Setting of the "Appearance" tab (F273).
    Autoplay,
    /// Setting of the "Appearance" tab (F301).
    HidePhotos,
}

impl PictureLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::Unavailable, Lang::Fr) => "Image indisponible",
            (Self::Unavailable, Lang::En) => "Picture unavailable",
            (Self::Loading, Lang::Fr) => "Chargement…",
            (Self::Loading, Lang::En) => "Loading…",
            (Self::TooLarge, Lang::Fr) => {
                "Image trop grande pour être affichée ici : « Enregistrer sous… » reste possible"
            }
            (Self::TooLarge, Lang::En) => {
                "Picture too large to be shown here: “Save as…” still works"
            }
            (Self::SaveAs, Lang::Fr) => "Enregistrer sous…",
            (Self::SaveAs, Lang::En) => "Save as…",
            (Self::Previous, Lang::Fr) => "Image précédente",
            (Self::Previous, Lang::En) => "Previous picture",
            (Self::Next, Lang::Fr) => "Image suivante",
            (Self::Next, Lang::En) => "Next picture",
            (Self::Close, Lang::Fr) => "Fermer",
            (Self::Close, Lang::En) => "Close",
            (Self::Autoplay, Lang::Fr) => "Animer les GIF automatiquement",
            (Self::Autoplay, Lang::En) => "Play GIFs automatically",
            (Self::HidePhotos, Lang::Fr) => "Masquer les photos de profil",
            (Self::HidePhotos, Lang::En) => "Hide profile pictures",
        }
    }
}

/// Place of the image shown among those of its message: "2 / 3".
pub fn position(index: usize, count: usize) -> String {
    format!("{} / {count}", index + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_label_exists_in_both_languages() {
        let all = [
            PictureLabel::Unavailable,
            PictureLabel::Loading,
            PictureLabel::TooLarge,
            PictureLabel::SaveAs,
            PictureLabel::Previous,
            PictureLabel::Next,
            PictureLabel::Close,
            PictureLabel::Autoplay,
            PictureLabel::HidePhotos,
        ];
        for label in all {
            assert!(!label.text(Lang::Fr).is_empty());
            assert!(!label.text(Lang::En).is_empty());
            assert_ne!(label.text(Lang::Fr), label.text(Lang::En), "{label:?}");
        }
        assert_eq!(position(1, 3), "2 / 3");
    }
}

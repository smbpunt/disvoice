//! Crayon et double appui, en français.

use crate::i18n::gestures::GestureLabel;

pub(crate) fn label(label: GestureLabel) -> &'static str {
    match label {
        GestureLabel::NameGone => "Ce que vous renommiez n'existe plus : rien n'a été enregistré.",
        GestureLabel::DeleteQuestion => "Supprimer ?",
    }
}

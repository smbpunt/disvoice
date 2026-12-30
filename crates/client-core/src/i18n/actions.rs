//! Actions of a message (F226, F227): the labels that are not those of an
//! existing action ("Réagir", "Répondre", "Modifier", "Épingler",
//! "Désépingler" and "Supprimer" keep theirs).

use super::{Lang, en, fr};

/// Label of the actions of a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionLabel {
    /// Menu entry that copies the selected text of the thread (F560).
    Copy,
    /// Menu entry that copies the text as written (F227).
    CopyText,
    /// Tooltip of "…", which opens the menu (F226).
    More,
    /// Tooltip of "Delete": what will be lost (F570).
    DeleteHint,
}

impl ActionLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::actions::label(self),
            Lang::En => en::actions::label(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F226, F227, F560: French and English labels.
    #[test]
    fn labels_exist_in_both_languages() {
        assert_eq!(ActionLabel::Copy.text(Lang::Fr), "Copier");
        assert_eq!(ActionLabel::Copy.text(Lang::En), "Copy");
        assert_eq!(ActionLabel::CopyText.text(Lang::Fr), "Copier le texte");
        assert_eq!(ActionLabel::More.text(Lang::Fr), "Plus");
        assert_eq!(ActionLabel::CopyText.text(Lang::En), "Copy text");
        assert_eq!(ActionLabel::More.text(Lang::En), "More");
    }
}

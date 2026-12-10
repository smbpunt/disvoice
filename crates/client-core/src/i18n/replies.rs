//! Réponses (F211 à F216) : action sur un message, bande au-dessus de la
//! saisie, ligne du message cité, case de l'onglet « Apparence » et envoi
//! refusé.

use super::{Lang, en, fr};

/// Libellé des réponses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyLabel {
    /// Action sur un message (F211).
    Reply,
    /// Ligne d'un message cité supprimé ou illisible (F213).
    Deleted,
    /// Case de l'onglet « Apparence » (F216).
    Notice,
    /// Envoi refusé parce que le message visé n'existe plus (F211).
    TargetGone,
}

impl ReplyLabel {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::replies::label(self),
            Lang::En => en::replies::label(self),
        }
    }
}

/// Phrase des réponses, avec ses paramètres.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyText {
    /// Bande au-dessus de la saisie, avec le pseudo de l'auteur du message
    /// visé (F211).
    ReplyingTo(String),
}

impl ReplyText {
    /// Texte dans la langue demandée.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::replies::text(self),
            Lang::En => en::replies::text(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les textes des réponses existent dans les deux langues.
    #[test]
    fn reply_texts_are_translated() {
        use ReplyLabel::{Deleted, Notice, Reply, TargetGone};
        let english: Vec<&str> = [Reply, Deleted, Notice, TargetGone]
            .into_iter()
            .map(|label| label.text(Lang::En))
            .collect();
        assert_eq!(
            english,
            [
                "Reply",
                "Message deleted",
                "Notify me when someone replies to my messages",
                "Reply not sent: the message you were replying to was deleted.",
            ]
        );
        let band = ReplyText::ReplyingTo("bob".into());
        assert_eq!(band.text(Lang::En), "Replying to bob");
        assert_eq!(band.text(Lang::Fr), "Réponse à bob");
    }
}

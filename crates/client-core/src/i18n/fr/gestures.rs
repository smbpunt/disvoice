//! Crayon et double appui, en français.

use crate::i18n::gestures::GestureLabel;

pub(crate) fn label(label: GestureLabel) -> &'static str {
    match label {
        GestureLabel::NameGone => "Ce que vous renommiez n'existe plus : rien n'a été enregistré.",
        GestureLabel::NameRefused => {
            "Vous ne pouvez plus changer ce pseudo : rien n'a été enregistré."
        }
        GestureLabel::GroupNameRefused => {
            "Vous ne pouvez plus changer le nom de ce groupe : rien n'a été enregistré."
        }
        GestureLabel::NameUnsaved => "Serveur injoignable : le nouveau nom n'a pas été enregistré.",
        GestureLabel::DeleteQuestion => "Supprimer ?",
        GestureLabel::RemoveQuestion => "Retirer ?",
        GestureLabel::ClearQuestion => "Vider ?",
        GestureLabel::StopQuestion => "Tout arrêter ?",
        GestureLabel::KickQuestion => "Expulser ?",
        GestureLabel::MakePublicQuestion => "Rendre public ?",
        GestureLabel::MakePublicHint => "Le mot de passe du serveur sera effacé",
    }
}

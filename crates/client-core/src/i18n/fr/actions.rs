//! Actions d'un message, en français.

use crate::i18n::actions::ActionLabel;

pub(crate) fn label(label: ActionLabel) -> &'static str {
    match label {
        ActionLabel::Copy => "Copier",
        ActionLabel::CopyText => "Copier le texte",
        ActionLabel::DeleteHint => "Supprimer ce message, pour tout le monde",
        ActionLabel::More => "Plus",
    }
}

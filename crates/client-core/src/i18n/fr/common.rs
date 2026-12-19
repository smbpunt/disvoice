//! Libellés communs, en français.

use crate::i18n::common::CommonLabel;

pub(crate) fn label(label: CommonLabel) -> &'static str {
    match label {
        CommonLabel::Cancel => "Annuler",
        CommonLabel::DirectUnavailable => "MP impossible.",
        CommonLabel::Close => "Fermer",
        CommonLabel::Confirm => "Confirmer",
        CommonLabel::Validate => "Valider",
        CommonLabel::Create => "Créer",
        CommonLabel::Delete => "Supprimer",
        CommonLabel::Edit => "Modifier",
        CommonLabel::Rename => "Renommer",
        CommonLabel::Remove => "Retirer",
        CommonLabel::Settings => "Réglages",
        CommonLabel::MoreOptionsSoon => "Plus d'options (bientôt)",
        CommonLabel::ProfileSoon => "Votre profil (bientôt)",
        CommonLabel::AppName => "disvoice",
    }
}

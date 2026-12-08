//! Identité et jeton admin, en français.

use crate::i18n::identity::{IdentityLabel, IdentityText};

pub(crate) fn label(label: IdentityLabel) -> &'static str {
    match label {
        IdentityLabel::PurposeTitle => "À quoi sert ce fichier",
        IdentityLabel::Purpose => {
            "Votre identité est une clé gardée sur cet ordinateur. C'est elle qui vous fait \
             reconnaître par chaque serveur : votre pseudo et vos rôles, admin compris, y sont \
             attachés. Le fichier exporté permet de la retrouver sur un autre ordinateur ou \
             après une réinstallation."
        }
        IdentityLabel::LossTitle => "Ce que vous perdez sans lui",
        IdentityLabel::Loss => {
            "Si cet ordinateur est perdu ou l'application réinstallée sans export, l'identité \
             est perdue : vous revenez comme un inconnu, vos pseudos restent réservés à \
             l'ancienne identité et vos droits d'admin disparaissent."
        }
        IdentityLabel::KeepTitle => "Où le garder",
        IdentityLabel::Keep => {
            "En lieu sûr et privé : clé USB rangée, gestionnaire de mots de passe, dossier \
             personnel sauvegardé. Ne le partagez pas : il contient votre clé secrète, et \
             quiconque l'a peut se faire passer pour vous."
        }
        IdentityLabel::Path => "Fichier (chemin complet)",
        IdentityLabel::PickExport => "Choisir où exporter…",
        IdentityLabel::PickImport => "Choisir un fichier…",
        IdentityLabel::Export => "Exporter",
        IdentityLabel::Import => "Importer",
        IdentityLabel::Replace => "Remplacer mon identité",
        IdentityLabel::BecomeAdmin => "Devenir admin",
        IdentityLabel::TokenHelp => {
            "Au premier démarrage, le serveur affiche dans ses logs un jeton à usage unique. \
             Le premier qui le saisit devient admin."
        }
        IdentityLabel::TokenField => "Jeton",
    }
}

pub(crate) fn text(text: &IdentityText) -> String {
    match text {
        IdentityText::PublicKey(key) => format!("CLÉ PUBLIQUE : {key}"),
    }
}

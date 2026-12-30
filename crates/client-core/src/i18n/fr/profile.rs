//! Profile, in French.

use crate::i18n::profile::{ProfileLabel, ProfileText, site_name};

pub(crate) fn label(label: ProfileLabel) -> &'static str {
    match label {
        ProfileLabel::Server => "Serveur",
        ProfileLabel::NoServer => NO_SERVER,
        ProfileLabel::Loading => "Lecture du profil…",
        ProfileLabel::Photo => "Photo de profil",
        ProfileLabel::ChoosePhoto => "Choisir une photo…",
        ProfileLabel::Preparing => "Préparation de la photo…",
        ProfileLabel::PreviewHint => "Aperçu : recadrée au centre, 256 px au plus.",
        ProfileLabel::RemovePhoto => "Retirer la photo",
        ProfileLabel::RemovePhotoQuestion => "Retirer la photo ?",
        ProfileLabel::Remove => "Retirer",
        ProfileLabel::Nickname => "Pseudo",
        ProfileLabel::Tagline => "Accroche",
        ProfileLabel::TaglineHint => TAGLINE_HINT,
        ProfileLabel::Links => "Liens",
        ProfileLabel::NoLinks => "Aucun lien.",
        ProfileLabel::LinkField => "Adresse de votre compte ou identifiant",
        ProfileLabel::AddLink => "Ajouter",
        ProfileLabel::RemoveLink => "Supprimer ce lien de votre profil",
        ProfileLabel::Save => "Enregistrer",
        ProfileLabel::Saving => "Enregistrement…",
        ProfileLabel::Saved => "Enregistré ✓",
        ProfileLabel::Status => "Statut",
        ProfileLabel::AutoAway => "Passer absent automatiquement",
        ProfileLabel::AwayDelay => "Après",
        ProfileLabel::Unavailable => "Indisponible sur ce système.",
        ProfileLabel::Identity => "Identité",
        ProfileLabel::Retry => "Réessayer",
        ProfileLabel::PhotoBusy => "Une photo est déjà en cours d'envoi.",
        ProfileLabel::PhotosHidden => "Les photos de profil sont masquées sur cet appareil.",
        ProfileLabel::OtherSite => "Ce site n'est pas dans la liste.",
        ProfileLabel::TooManyLinks => "Cinq liens au plus.",
        ProfileLabel::DuplicateLink => "Ce lien est déjà dans la liste.",
        ProfileLabel::GifRefused => "Les GIF ne sont pas acceptés comme photo de profil.",
        ProfileLabel::TooHeavy => "Image trop lourde (2 Mo au plus).",
        ProfileLabel::NotAnImage => "Ce fichier n'est pas une image PNG, JPEG ou WebP.",
        ProfileLabel::TooManyPixels => "Image trop grande pour être préparée.",
        ProfileLabel::NotPrepared => "La photo n'a pas pu être préparée.",
        ProfileLabel::TaglineInvalid => "Cette accroche contient un caractère refusé.",
        ProfileLabel::PartDisabled => "Cette partie du profil est désactivée sur ce serveur.",
        ProfileLabel::AvatarTooLarge => "Photo trop lourde pour le serveur (256 Kio au plus).",
        ProfileLabel::ServerNotAnImage => SERVER_NOT_AN_IMAGE,
        ProfileLabel::UploadExpired => "Envoi expiré : choisissez la photo de nouveau.",
        ProfileLabel::UploadIncomplete => "Envoi incomplet : choisissez la photo de nouveau.",
        ProfileLabel::NoPhoto => "Vous n'avez pas de photo sur ce serveur.",
        ProfileLabel::Site(site) => site_name(site),
    }
}

pub(crate) fn text(text: &ProfileText) -> String {
    match text {
        ProfileText::NicknameNow { server, nickname } => {
            format!("Votre pseudo sur {server} est maintenant {nickname}.")
        }
        ProfileText::NicknameTaken => "Ce pseudo est déjà pris sur ce serveur.".to_owned(),
        ProfileText::NicknameFailed(reason) => format!("Pseudo non changé : {reason}"),
        ProfileText::InvalidHandle(site) => {
            format!("Identifiant invalide pour {}.", site_name(*site))
        }
        ProfileText::NotSaved(reason) => format!("Non enregistré : {reason}"),
        ProfileText::Minutes(minutes) => format!("{minutes} minutes"),
    }
}

/// No server connected: what the page still sets (F304).
const NO_SERVER: &str = "Aucun serveur connecté : photo, pseudo, accroche et liens se \
                         règlent pour un serveur connecté.";

/// What the tagline accepts (F293).
const TAGLINE_HINT: &str = "Une ligne, 100 caractères au plus. Vide, l'accroche est retirée.";

/// `not_an_image` (F298).
const SERVER_NOT_AN_IMAGE: &str = "Le serveur n'a pas reconnu l'image : choisissez-la de nouveau.";

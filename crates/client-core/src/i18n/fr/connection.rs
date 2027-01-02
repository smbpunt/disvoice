//! Connexions et refus du serveur, en français.

use disvoice_protocol::{BanExpiry, ErrorCode};

use crate::app::TimeZoneChoice;
use crate::i18n::connection::ConnectionText;
use crate::i18n::{CommonLabel, Lang, VersionText};
use crate::servers::{ConnectionStatus, Outdated, RequestError, RetryCause, StopReason};

/// Pseudo refusé (F04).
const NICKNAME_TAKEN: &str = "Ce pseudo est lié à une autre identité sur ce serveur";

pub(crate) fn text(text: &ConnectionText) -> String {
    match text {
        ConnectionText::Status(status, zone) => status_text(status, *zone),
        ConnectionText::Stopped(reason, zone) => stop_reason(reason, *zone),
        ConnectionText::Retry(cause) => retry_cause(*cause).to_owned(),
        ConnectionText::Refusal(code, zone) => refusal(code, *zone),
        ConnectionText::Request(error, zone) => request_error(error, *zone),
    }
}

fn status_text(status: &ConnectionStatus, zone: TimeZoneChoice) -> String {
    match status {
        ConnectionStatus::Connecting => "Connexion…".to_owned(),
        ConnectionStatus::Connected => "Connecté".to_owned(),
        ConnectionStatus::Reconnecting {
            attempt,
            retry_in,
            cause,
        } => format!(
            "Reconnexion en cours ({}) : essai {attempt} dans {} s",
            retry_cause(*cause),
            retry_in.as_secs().max(1)
        ),
        ConnectionStatus::Stopped(StopReason::Refused(ErrorCode::NicknameTaken)) => format!(
            "{} : si vous avez importé une identité, retirez ce serveur puis \
             ajoutez-le avec le pseudo de cette identité",
            NICKNAME_TAKEN
        ),
        ConnectionStatus::Stopped(reason) => stop_reason(reason, zone),
    }
}

fn retry_cause(cause: RetryCause) -> &'static str {
    match cause {
        RetryCause::Lost => "serveur injoignable",
        RetryCause::ServerShutdown => "serveur arrêté",
        RetryCause::ServerFull => "serveur plein",
        RetryCause::ServerBusy => "le serveur ne répond pas",
        RetryCause::RateLimited => "trop de tentatives, le serveur fait patienter",
    }
}

fn stop_reason(reason: &StopReason, zone: TimeZoneChoice) -> String {
    match reason {
        StopReason::Removed => "Déconnecté".to_owned(),
        StopReason::Kicked => "Expulsé par un modérateur".to_owned(),
        StopReason::Banned(expiry) => banned(*expiry, zone),
        StopReason::SessionReplaced => {
            "Déconnecté : votre identité s'est connectée ailleurs".to_owned()
        }
        StopReason::Refused(code) => refusal(code, zone),
        StopReason::CertificateChanged { .. } => {
            "Connexion bloquée : le certificat du serveur a changé".to_owned()
        }
        StopReason::UnsupportedVersion {
            outdated: Outdated::Client,
            ..
        } => VersionText::ClientOutdated.text(Lang::Fr).to_owned(),
        StopReason::UnsupportedVersion {
            outdated: Outdated::Server,
            ..
        } => VersionText::ServerOutdated.text(Lang::Fr).to_owned(),
        StopReason::UnknownCause => VersionText::UnknownDisconnection.text(Lang::Fr).to_owned(),
        StopReason::Unusable(detail) => format!("Adresse inutilisable : {detail}"),
    }
}

fn refusal(code: &ErrorCode, zone: TimeZoneChoice) -> String {
    let text = match code {
        ErrorCode::WrongPassword => "Mot de passe du serveur incorrect",
        ErrorCode::PasswordRequired => "Serveur protégé par mot de passe. Veuillez le saisir.",
        ErrorCode::NicknameTaken => NICKNAME_TAKEN,
        ErrorCode::Banned { expiry } => return banned(*expiry, zone),
        ErrorCode::ServerFull => "Le serveur est plein",
        ErrorCode::TooManyAttempts { retry_after_secs } => {
            return format!("Trop de tentatives : réessayer dans {retry_after_secs} s");
        }
        // The server refuses a client too old for it.
        ErrorCode::UnsupportedVersion { .. } => VersionText::ClientOutdated.text(Lang::Fr),
        ErrorCode::UnsupportedRequest => VersionText::UnknownRequest.text(Lang::Fr),
        ErrorCode::Unknown => VersionText::UnknownRefusal.text(Lang::Fr),
        ErrorCode::AuthenticationFailed => "Identité refusée par le serveur",
        ErrorCode::Forbidden => "Vous n'avez pas ce droit",
        ErrorCode::NotFound => "Introuvable (supprimé entre-temps ?)",
        ErrorCode::InvalidState => "Action impossible pour l'instant",
        ErrorCode::RoleCycle => "Impossible : ce rôle a déjà les droits de celui-ci",
        ErrorCode::ConfirmationRequired { .. } => {
            "Rien n'est changé : ce changement doit d'abord être confirmé"
        }
        ErrorCode::ChannelWouldOpen => {
            "Impossible : des rôles qui ne voient pas ce canal le verraient. Seul un admin peut le faire."
        }
        ErrorCode::HoldsHiddenChannel => {
            "Impossible : cette catégorie contient un canal que vous ne voyez pas"
        }
        ErrorCode::ChannelWouldBeHidden => "Impossible : vous ne verriez pas le canal créé ici",
        ErrorCode::HandshakeTimeout => "Le serveur n'a pas reçu de réponse à temps",
        ErrorCode::Internal => "Erreur interne du serveur",
        ErrorCode::InvalidConfig { line, message } => {
            return match line {
                Some(line) => format!("Configuration refusée, ligne {line} : {message}"),
                None => format!("Configuration refusée : {message}"),
            };
        }
        ErrorCode::ConfigConflict { .. } => {
            "La configuration a changé depuis sa lecture : la relire"
        }
        ErrorCode::DeletionsNotAllowed => "Le plan supprime des éléments : suppressions refusées",
        ErrorCode::TotalQuotaLocked => "Le quota total est fixé par l'environnement du serveur",
        ErrorCode::ConfigTooLarge => "Configuration trop grande pour être transmise",
        ErrorCode::ShareLimitReached => "Trois partages d'écran sont déjà en cours dans ce canal",
        ErrorCode::WebcamLimitReached => "Trop de webcams sont déjà allumées dans ce canal",
        // Textes de F209 et F217.
        ErrorCode::ReactionLimitReached => "Ce message a déjà 5 réactions différentes.",
        ErrorCode::PinLimitReached => "Ce canal a déjà 50 messages épinglés.",
        // Texts of F318.
        ErrorCode::ConversationFull => "Un groupe compte 10 participants au plus.",
        ErrorCode::ConversationLimitReached => "Limite de 100 groupes atteinte.",
        // Texts of F335 and F336, without any other detail.
        ErrorCode::DirectUnavailable => CommonLabel::DirectUnavailable.text(Lang::Fr),
        ErrorCode::BlockLimitReached => "Vous avez déjà bloqué 100 membres.",
        ErrorCode::MalformedMessage
        | ErrorCode::AuthRequired
        | ErrorCode::AlreadyAuthenticated
        | ErrorCode::InvalidAdminToken
        | ErrorCode::FilesNotAllowed
        | ErrorCode::FileTooLarge { .. }
        | ErrorCode::StorageQuotaReached { .. }
        | ErrorCode::TooManyUploads
        | ErrorCode::UnknownUpload
        | ErrorCode::UploadIncomplete
        | ErrorCode::GifLibraryDisabled
        | ErrorCode::NotAGif
        | ErrorCode::ProfilePartDisabled
        | ErrorCode::AvatarTooLarge { .. }
        | ErrorCode::NotAnImage
        | ErrorCode::ConversationReadOnly
        | ErrorCode::DirectMessagesDisabled
        | ErrorCode::GroupsDisabled
        | ErrorCode::ServerPhotoDisabled
        | ErrorCode::InvalidTheme
        | ErrorCode::BackgroundTooLarge => "Requête refusée par le serveur",
    };
    text.to_owned()
}

fn request_error(error: &RequestError, zone: TimeZoneChoice) -> String {
    match error {
        RequestError::UnknownServer => "Serveur retiré".to_owned(),
        RequestError::NotConnected | RequestError::StillRunning => {
            "Pas connecté au serveur".to_owned()
        }
        RequestError::Interrupted => "Connexion coupée avant la réponse".to_owned(),
        RequestError::Reserved | RequestError::Inconsistent => "Action indisponible ici".to_owned(),
        RequestError::UnknownValue => VersionText::UnknownValue.text(Lang::Fr).to_owned(),
        RequestError::Rejected(code) => refusal(code, zone),
    }
}

fn banned(expiry: BanExpiry, zone: TimeZoneChoice) -> String {
    match expiry {
        BanExpiry::Permanent => "Banni définitivement de ce serveur".to_owned(),
        BanExpiry::Until { at } => {
            format!("Banni jusqu'au {}", zone.format_in(at, Lang::Fr))
        }
    }
}

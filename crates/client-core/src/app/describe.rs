//! Textes lisibles pour l'utilisateur : état des connexions, refus du
//! serveur, échecs des requêtes.

use disvoice_protocol::{BanExpiry, ErrorCode};

use super::time::TimeZoneChoice;
use crate::servers::{ConnectionStatus, RequestError, RetryCause, StopReason};

/// État d'une connexion, en quelques mots.
pub(crate) fn status(status: &ConnectionStatus, zone: TimeZoneChoice) -> String {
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
        ConnectionStatus::Stopped(reason) => stopped_server(reason, zone),
    }
}

/// Arrêt d'un serveur déjà enregistré : comme [`stop_reason`], avec la
/// marche à suivre pour un pseudo refusé (F03 + F04 : après un import, le
/// pseudo enregistré peut appartenir à l'ancienne identité).
fn stopped_server(reason: &StopReason, zone: TimeZoneChoice) -> String {
    if let StopReason::Refused(ErrorCode::NicknameTaken) = reason {
        return format!(
            "{} : si vous avez importé une identité, retirez ce serveur puis \
             ajoutez-le avec le pseudo de cette identité",
            NICKNAME_TAKEN
        );
    }
    stop_reason(reason, zone)
}

/// Pseudo refusé (F04).
const NICKNAME_TAKEN: &str = "Ce pseudo est lié à une autre identité sur ce serveur";

/// Pourquoi la connexion est à refaire.
pub(crate) fn retry_cause(cause: RetryCause) -> &'static str {
    match cause {
        RetryCause::Lost => "serveur injoignable",
        RetryCause::ServerShutdown => "serveur arrêté",
        RetryCause::ServerFull => "serveur plein",
        RetryCause::ServerBusy => "le serveur ne répond pas",
        RetryCause::RateLimited => "trop de tentatives, le serveur fait patienter",
    }
}

/// Pourquoi la connexion est arrêtée.
pub(crate) fn stop_reason(reason: &StopReason, zone: TimeZoneChoice) -> String {
    match reason {
        StopReason::Removed => "Déconnecté".to_owned(),
        StopReason::Kicked => "Expulsé par un admin".to_owned(),
        StopReason::Banned(expiry) => banned(*expiry, zone),
        StopReason::SessionReplaced => {
            "Déconnecté : votre identité s'est connectée ailleurs".to_owned()
        }
        StopReason::Refused(code) => refusal(code, zone),
        StopReason::CertificateChanged { .. } => {
            "Connexion bloquée : le certificat du serveur a changé".to_owned()
        }
        StopReason::UnsupportedVersion { server } => {
            format!("Version du serveur incompatible ({server})")
        }
        StopReason::Unusable(detail) => format!("Adresse inutilisable : {detail}"),
    }
}

/// Refus du serveur, à la connexion ou à une requête.
pub(crate) fn refusal(code: &ErrorCode, zone: TimeZoneChoice) -> String {
    let text = match code {
        ErrorCode::WrongPassword => "Mot de passe du serveur incorrect",
        ErrorCode::PasswordRequired => "Serveur protégé par mot de passe. Veuillez le saisir.",
        ErrorCode::NicknameTaken => NICKNAME_TAKEN,
        ErrorCode::Banned { expiry } => return banned(*expiry, zone),
        ErrorCode::ServerFull => "Le serveur est plein",
        ErrorCode::TooManyAttempts { retry_after_secs } => {
            return format!("Trop de tentatives : réessayer dans {retry_after_secs} s");
        }
        ErrorCode::UnsupportedVersion { server_version } => {
            return format!("Version du serveur incompatible ({server_version})");
        }
        ErrorCode::AuthenticationFailed => "Identité refusée par le serveur",
        ErrorCode::Forbidden => "Action réservée aux admins",
        ErrorCode::NotFound => "Introuvable (supprimé entre-temps ?)",
        ErrorCode::InvalidState => "Action impossible pour l'instant",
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
        ErrorCode::ConfigTooLarge => "Configuration trop grande pour être transmise",
        ErrorCode::ShareLimitReached => "Trois partages d'écran sont déjà en cours dans ce canal",
        ErrorCode::MalformedMessage
        | ErrorCode::AuthRequired
        | ErrorCode::AlreadyAuthenticated
        | ErrorCode::InvalidAdminToken => "Requête refusée par le serveur",
    };
    text.to_owned()
}

/// Échec d'une requête passée par le gestionnaire.
pub(crate) fn request_error(error: &RequestError, zone: TimeZoneChoice) -> String {
    match error {
        RequestError::UnknownServer => "Serveur retiré".to_owned(),
        RequestError::NotConnected | RequestError::StillRunning => {
            "Pas connecté au serveur".to_owned()
        }
        RequestError::Interrupted => "Connexion coupée avant la réponse".to_owned(),
        RequestError::Reserved => "Action indisponible ici".to_owned(),
        RequestError::Rejected(code) => refusal(code, zone),
    }
}

fn banned(expiry: BanExpiry, zone: TimeZoneChoice) -> String {
    match expiry {
        BanExpiry::Permanent => "Banni définitivement de ce serveur".to_owned(),
        BanExpiry::Until { at } => format!("Banni jusqu'au {}", zone.format(at)),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use disvoice_protocol::Timestamp;

    use super::*;

    const UTC: TimeZoneChoice = TimeZoneChoice::Fixed(0);

    #[test]
    fn refusals_are_readable() {
        let wrong = StopReason::Refused(ErrorCode::WrongPassword);
        assert_eq!(
            stop_reason(&wrong, UTC),
            "Mot de passe du serveur incorrect"
        );
        let taken = StopReason::Refused(ErrorCode::NicknameTaken);
        assert_eq!(
            stop_reason(&taken, UTC),
            "Ce pseudo est lié à une autre identité sur ce serveur"
        );
        // Serveur de la liste : la marche à suivre est donnée.
        let stopped = super::status(&ConnectionStatus::Stopped(taken), UTC);
        assert!(stopped.contains("importé une identité"), "{stopped}");
        assert!(stopped.contains("retirez ce serveur"), "{stopped}");
        let banned = StopReason::Banned(BanExpiry::Until {
            at: Timestamp(1_795_784_709_000),
        });
        assert_eq!(stop_reason(&banned, UTC), "Banni jusqu'au 27/11/2026 13:05");
    }

    #[test]
    fn reconnection_is_visible() {
        let status = ConnectionStatus::Reconnecting {
            attempt: 2,
            retry_in: Duration::from_millis(1500),
            cause: RetryCause::ServerFull,
        };
        assert_eq!(
            super::status(&status, UTC),
            "Reconnexion en cours (serveur plein) : essai 2 dans 1 s"
        );
    }
}

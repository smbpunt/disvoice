//! État des connexions en français, pour l'export de débogage, qui n'est
//! pas traduit (F189). L'interface prend ces textes dans sa langue par
//! [`ConnectionText`] (F188).

use super::time::TimeZoneChoice;
use crate::i18n::{ConnectionText, Lang};
use crate::servers::ConnectionStatus;
#[cfg(test)]
use crate::servers::{RetryCause, StopReason};
#[cfg(test)]
use disvoice_protocol::{BanExpiry, ErrorCode};

/// État d'une connexion, en quelques mots, en français.
pub(crate) fn status(status: &ConnectionStatus, zone: TimeZoneChoice) -> String {
    ConnectionText::Status(status.clone(), zone).text(Lang::Fr)
}

/// Pourquoi la connexion est arrêtée, en français, tel que les tests du
/// module le vérifient.
#[cfg(test)]
fn stop_reason(reason: &StopReason, zone: TimeZoneChoice) -> String {
    ConnectionText::Stopped(reason.clone(), zone).text(Lang::Fr)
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

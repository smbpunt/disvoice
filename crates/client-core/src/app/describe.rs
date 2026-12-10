//! State of the connections in French, for the debug export, which is not
//! translated (F189). The interface takes these texts in its language through
//! [`ConnectionText`] (F188).

use super::time::TimeZoneChoice;
use crate::i18n::{ConnectionText, Lang};
use crate::servers::ConnectionStatus;
#[cfg(test)]
use crate::servers::{RetryCause, StopReason};
#[cfg(test)]
use disvoice_protocol::{BanExpiry, ErrorCode};

/// State of a connection, in a few words, in French.
pub(crate) fn status(status: &ConnectionStatus, zone: TimeZoneChoice) -> String {
    ConnectionText::Status(status.clone(), zone).text(Lang::Fr)
}

/// Why the connection is stopped, in French, as the module's tests
/// check it.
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
        // Server of the list: the way forward is given.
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

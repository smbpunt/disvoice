//! Faut-il se reconnecter (F08) ? Décision pure, d'après la cause de la
//! coupure : le serveur s'est arrêté ou le réseau a lâché, on réessaie ;
//! on a été expulsé, banni, remplacé ou refusé, on s'arrête.

use std::time::Duration;

use disvoice_protocol::{BanExpiry, DisconnectReason, ErrorCode};

use crate::connection::ConnectError;
use crate::fingerprint::Fingerprint;

/// État de la connexion à un serveur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionStatus {
    /// Première tentative en cours.
    Connecting,
    /// Connecté et authentifié ; l'état est synchronisé.
    Connected,
    /// Coupé : l'essai numéro `attempt` part dans `retry_in`.
    Reconnecting {
        /// Numéro de l'essai, à partir de 1.
        attempt: u32,
        /// Attente avant cet essai.
        retry_in: Duration,
        /// Cause de l'échec précédent.
        cause: RetryCause,
    },
    /// Arrêté pour de bon : aucune nouvelle tentative.
    Stopped(StopReason),
}

#[cfg(feature = "share")]
impl ConnectionStatus {
    /// Aucune session ouverte : les requêtes parties n'auront pas de
    /// réponse. `Connected` arrive après la synchronisation (`Welcome`) :
    /// les requêtes faites à la synchronisation sont alors en route.
    pub(crate) fn without_session(&self) -> bool {
        match self {
            Self::Connecting | Self::Reconnecting { .. } | Self::Stopped(_) => true,
            Self::Connected => false,
        }
    }
}

/// Pourquoi la connexion est à refaire : de quoi l'expliquer à l'utilisateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryCause {
    /// Réseau coupé, serveur injoignable ou muet.
    Lost,
    /// Le serveur s'est arrêté.
    ServerShutdown,
    /// Le serveur a atteint son nombre maximum d'utilisateurs.
    ServerFull,
    /// Le serveur n'a pas pu répondre (erreur interne, délai dépassé).
    ServerBusy,
    /// Trop d'échecs depuis cette adresse IP : le serveur fait patienter.
    RateLimited,
}

/// Pourquoi la connexion à un serveur est arrêtée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    /// Serveur retiré, ou gestionnaire fermé.
    Removed,
    /// Expulsé par un admin.
    Kicked,
    /// Banni (F41).
    Banned(BanExpiry),
    /// Une autre connexion de la même identité a pris la place.
    SessionReplaced,
    /// Le serveur refuse l'authentification (mot de passe, pseudo…).
    Refused(ErrorCode),
    /// Le certificat a changé depuis la première connexion.
    CertificateChanged {
        /// Empreinte épinglée.
        expected: Fingerprint,
        /// Empreinte présentée.
        presented: Fingerprint,
    },
    /// Le serveur parle une autre version du protocole.
    UnsupportedVersion {
        /// Version du serveur.
        server: u32,
    },
    /// Adresse inutilisable ou serveur sans certificat.
    Unusable(UnusableAddress),
}

/// Pourquoi l'adresse d'un serveur est inutilisable ; le message, en
/// français, est celui des journaux et de l'interface en français.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UnusableAddress {
    /// Nom d'hôte inutilisable pour TLS.
    #[error("nom d'hôte invalide : {0}")]
    InvalidHost(String),
    /// Le serveur n'a présenté aucun certificat.
    #[error("le serveur n'a présenté aucun certificat")]
    MissingCertificate,
}

/// Cause d'une coupure ou d'un échec de connexion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Interruption {
    /// Le serveur a fermé la session en annonçant pourquoi.
    Disconnected(DisconnectReason),
    /// Le serveur a refusé l'authentification.
    Refused(ErrorCode),
    /// Échec qui ne se réglera pas en réessayant.
    Fatal(StopReason),
    /// Réseau coupé, serveur injoignable ou muet.
    Lost,
}

/// Que faire après une coupure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Decision {
    /// Réessayer, pas avant `at_least`.
    Retry {
        /// Attente minimale imposée par le serveur.
        at_least: Duration,
        /// Cause à annoncer pendant l'attente.
        cause: RetryCause,
    },
    /// Ne plus réessayer.
    Stop(StopReason),
}

/// Réessayer sans attente imposée.
const fn retry(cause: RetryCause) -> Decision {
    Decision::Retry {
        at_least: Duration::ZERO,
        cause,
    }
}

impl From<&ConnectError> for Interruption {
    fn from(error: &ConnectError) -> Self {
        match error {
            ConnectError::Io(_)
            | ConnectError::Tls(_)
            | ConnectError::Timeout
            | ConnectError::Connection(_)
            | ConnectError::KnownServers(_) => Self::Lost,
            ConnectError::Rejected(code) => Self::Refused(code.clone()),
            ConnectError::CertificateChanged {
                expected,
                presented,
            } => Self::Fatal(StopReason::CertificateChanged {
                expected: *expected,
                presented: *presented,
            }),
            ConnectError::UnsupportedVersion { server } => {
                Self::Fatal(StopReason::UnsupportedVersion { server: *server })
            }
            ConnectError::InvalidHost(host) => Self::Fatal(StopReason::Unusable(
                UnusableAddress::InvalidHost(host.clone()),
            )),
            ConnectError::MissingCertificate => {
                Self::Fatal(StopReason::Unusable(UnusableAddress::MissingCertificate))
            }
        }
    }
}

/// Décide de la suite après une coupure.
pub(crate) fn decide(interruption: &Interruption) -> Decision {
    match interruption {
        Interruption::Lost => retry(RetryCause::Lost),
        Interruption::Fatal(reason) => Decision::Stop(reason.clone()),
        Interruption::Disconnected(reason) => after_disconnect(reason),
        Interruption::Refused(code) => after_refusal(code),
    }
}

fn after_disconnect(reason: &DisconnectReason) -> Decision {
    match reason {
        DisconnectReason::ServerShutdown => retry(RetryCause::ServerShutdown),
        DisconnectReason::Kicked => Decision::Stop(StopReason::Kicked),
        DisconnectReason::Banned { expiry } => Decision::Stop(StopReason::Banned(*expiry)),
        DisconnectReason::SessionReplaced => Decision::Stop(StopReason::SessionReplaced),
    }
}

fn after_refusal(code: &ErrorCode) -> Decision {
    match code {
        // Passagers : le serveur est plein, occupé ou trop sollicité.
        ErrorCode::ServerFull => retry(RetryCause::ServerFull),
        ErrorCode::HandshakeTimeout | ErrorCode::Internal => retry(RetryCause::ServerBusy),
        ErrorCode::TooManyAttempts { retry_after_secs } => Decision::Retry {
            at_least: Duration::from_secs(*retry_after_secs),
            cause: RetryCause::RateLimited,
        },
        ErrorCode::Banned { expiry } => Decision::Stop(StopReason::Banned(*expiry)),
        ErrorCode::UnsupportedVersion { server_version } => {
            Decision::Stop(StopReason::UnsupportedVersion {
                server: *server_version,
            })
        }
        // Définitifs : réessayer redonnerait le même refus.
        ErrorCode::WrongPassword
        | ErrorCode::PasswordRequired
        | ErrorCode::NicknameTaken
        | ErrorCode::AuthenticationFailed
        | ErrorCode::MalformedMessage
        | ErrorCode::AuthRequired
        | ErrorCode::AlreadyAuthenticated
        | ErrorCode::Forbidden
        | ErrorCode::NotFound
        | ErrorCode::InvalidState
        | ErrorCode::InvalidAdminToken
        | ErrorCode::InvalidConfig { .. }
        | ErrorCode::ConfigConflict { .. }
        | ErrorCode::DeletionsNotAllowed
        | ErrorCode::ConfigTooLarge
        | ErrorCode::ShareLimitReached
        | ErrorCode::ReactionLimitReached
        | ErrorCode::PinLimitReached => Decision::Stop(StopReason::Refused(code.clone())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_loss_and_shutdown_are_retried() {
        assert_eq!(decide(&Interruption::Lost), retry(RetryCause::Lost));
        let shutdown = Interruption::Disconnected(DisconnectReason::ServerShutdown);
        assert_eq!(decide(&shutdown), retry(RetryCause::ServerShutdown));
        assert_eq!(
            decide(&Interruption::Refused(ErrorCode::ServerFull)),
            retry(RetryCause::ServerFull)
        );
        assert_eq!(
            decide(&Interruption::Refused(ErrorCode::Internal)),
            retry(RetryCause::ServerBusy)
        );
    }

    #[test]
    fn sanctions_and_replacement_stop() {
        let banned = BanExpiry::Permanent;
        let cases = [
            (DisconnectReason::Kicked, StopReason::Kicked),
            (
                DisconnectReason::Banned { expiry: banned },
                StopReason::Banned(banned),
            ),
            (
                DisconnectReason::SessionReplaced,
                StopReason::SessionReplaced,
            ),
        ];
        for (reason, stop) in cases {
            assert_eq!(
                decide(&Interruption::Disconnected(reason)),
                Decision::Stop(stop)
            );
        }
        let refused = Interruption::Refused(ErrorCode::Banned { expiry: banned });
        assert_eq!(decide(&refused), Decision::Stop(StopReason::Banned(banned)));
    }

    #[test]
    fn wrong_password_stops() {
        assert_eq!(
            decide(&Interruption::Refused(ErrorCode::WrongPassword)),
            Decision::Stop(StopReason::Refused(ErrorCode::WrongPassword))
        );
        assert_eq!(
            decide(&Interruption::Refused(ErrorCode::PasswordRequired)),
            Decision::Stop(StopReason::Refused(ErrorCode::PasswordRequired))
        );
    }

    #[test]
    fn rate_limit_sets_a_minimum_delay() {
        let limited = Interruption::Refused(ErrorCode::TooManyAttempts {
            retry_after_secs: 42,
        });
        assert_eq!(
            decide(&limited),
            Decision::Retry {
                at_least: Duration::from_secs(42),
                cause: RetryCause::RateLimited,
            }
        );
    }

    #[test]
    fn connect_errors_are_classified() {
        let timeout = Interruption::from(&ConnectError::Timeout);
        assert_eq!(timeout, Interruption::Lost);
        let old = Interruption::from(&ConnectError::UnsupportedVersion { server: 9 });
        assert_eq!(
            decide(&old),
            Decision::Stop(StopReason::UnsupportedVersion { server: 9 })
        );
    }
}

//! Should we reconnect (F08)? Pure decision, from the cause of the
//! cut: the server stopped or the network dropped, we retry;
//! we were kicked, banned, replaced or refused, we stop.

use std::time::Duration;

use disvoice_protocol::{BanExpiry, DisconnectReason, ErrorCode};

use crate::connection::ConnectError;
use crate::fingerprint::Fingerprint;

/// State of the connection to a server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionStatus {
    /// First attempt in progress.
    Connecting,
    /// Connected and authenticated; the state is synchronised.
    Connected,
    /// Cut: try number `attempt` goes in `retry_in`.
    Reconnecting {
        /// Number of the try, starting at 1.
        attempt: u32,
        /// Attente avant cet essai.
        retry_in: Duration,
        /// Cause of the previous failure.
        cause: RetryCause,
    },
    /// Stopped for good: no new attempt.
    Stopped(StopReason),
}

#[cfg(feature = "share")]
impl ConnectionStatus {
    /// No open session: the requests sent will get no
    /// response. `Connected` arrives after synchronisation (`Welcome`):
    /// requests made at synchronisation are then on their way.
    pub(crate) fn without_session(&self) -> bool {
        match self {
            Self::Connecting | Self::Reconnecting { .. } | Self::Stopped(_) => true,
            Self::Connected => false,
        }
    }
}

/// Why the connection must be redone: enough to explain it to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryCause {
    /// Network cut, server unreachable or silent.
    Lost,
    /// The server stopped.
    ServerShutdown,
    /// The server reached its maximum number of users.
    ServerFull,
    /// The server could not answer (internal error, timeout).
    ServerBusy,
    /// Too many failures from this IP address: the server makes it wait.
    RateLimited,
}

/// Why the connection to a server is stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    /// Server removed, or manager closed.
    Removed,
    /// Kicked by an admin.
    Kicked,
    /// Banni (F41).
    Banned(BanExpiry),
    /// Another connection of the same identity took the place.
    SessionReplaced,
    /// The server refuses authentication (password, nickname...).
    Refused(ErrorCode),
    /// The certificate changed since the first connection.
    CertificateChanged {
        /// Pinned fingerprint.
        expected: Fingerprint,
        /// Presented fingerprint.
        presented: Fingerprint,
    },
    /// The versions of the two sides do not go together (F623).
    UnsupportedVersion {
        /// The side to update.
        outdated: Outdated,
        /// Server version.
        server: u32,
    },
    /// The server closed the session, for a reason this version does not know.
    UnknownCause,
    /// Unusable address or server without a certificate.
    Unusable(UnusableAddress),
}

/// The side whose version is too old for the other one, the one to update
/// (F623).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outdated {
    /// This program: the server refused its version.
    Client,
    /// The server: this program refused its version.
    Server,
}

/// Why a server's address is unusable; the message, in
/// French, is the one of the logs and of the French interface.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UnusableAddress {
    /// Host name unusable for TLS.
    #[error("nom d'hôte invalide : {0}")]
    InvalidHost(String),
    /// The server presented no certificate.
    #[error("le serveur n'a présenté aucun certificat")]
    MissingCertificate,
}

/// Cause of a cut or of a connection failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Interruption {
    /// The server closed the session, announcing why.
    Disconnected(DisconnectReason),
    /// The server refused authentication.
    Refused(ErrorCode),
    /// Failure that will not be fixed by retrying.
    Fatal(StopReason),
    /// Network cut, server unreachable or silent.
    Lost,
}

/// What to do after a cut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Decision {
    /// Retry, not before `at_least`.
    Retry {
        /// Minimum wait imposed by the server.
        at_least: Duration,
        /// Cause to announce during the wait.
        cause: RetryCause,
    },
    /// Stop retrying.
    Stop(StopReason),
}

/// Retry without imposed wait.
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
                Self::Fatal(StopReason::UnsupportedVersion {
                    outdated: Outdated::Server,
                    server: *server,
                })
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

/// Decides what follows after a cut.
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
        // It may be for good: the user connects again if they want to.
        DisconnectReason::Unknown => Decision::Stop(StopReason::UnknownCause),
    }
}

fn after_refusal(code: &ErrorCode) -> Decision {
    match code {
        // Transient: the server is full, busy or overloaded.
        ErrorCode::ServerFull => retry(RetryCause::ServerFull),
        ErrorCode::HandshakeTimeout | ErrorCode::Internal => retry(RetryCause::ServerBusy),
        ErrorCode::TooManyAttempts { retry_after_secs } => Decision::Retry {
            at_least: Duration::from_secs(*retry_after_secs),
            cause: RetryCause::RateLimited,
        },
        ErrorCode::Banned { expiry } => Decision::Stop(StopReason::Banned(*expiry)),
        ErrorCode::UnsupportedVersion { server_version } => {
            Decision::Stop(StopReason::UnsupportedVersion {
                outdated: Outdated::Client,
                server: *server_version,
            })
        }
        // Final: retrying would give the same refusal again.
        ErrorCode::WrongPassword
        | ErrorCode::PasswordRequired
        | ErrorCode::NicknameTaken
        | ErrorCode::AuthenticationFailed
        | ErrorCode::MalformedMessage
        | ErrorCode::UnsupportedRequest
        | ErrorCode::AuthRequired
        | ErrorCode::AlreadyAuthenticated
        | ErrorCode::Forbidden
        | ErrorCode::NotFound
        | ErrorCode::InvalidState
        | ErrorCode::RoleCycle
        | ErrorCode::ChannelWouldOpen
        | ErrorCode::ConfirmationRequired { .. }
        | ErrorCode::HoldsHiddenChannel
        | ErrorCode::ChannelWouldBeHidden
        | ErrorCode::InvalidAdminToken
        | ErrorCode::InvalidConfig { .. }
        | ErrorCode::ConfigConflict { .. }
        | ErrorCode::DeletionsNotAllowed
        | ErrorCode::ConfigTooLarge
        | ErrorCode::ShareLimitReached
        | ErrorCode::WebcamLimitReached
        | ErrorCode::ReactionLimitReached
        | ErrorCode::PinLimitReached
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
        | ErrorCode::DirectUnavailable
        | ErrorCode::ConversationReadOnly
        | ErrorCode::DirectMessagesDisabled
        | ErrorCode::GroupsDisabled
        | ErrorCode::ConversationFull
        | ErrorCode::ConversationLimitReached
        | ErrorCode::BlockLimitReached
        | ErrorCode::ServerPhotoDisabled
        | ErrorCode::InvalidTheme
        | ErrorCode::BackgroundTooLarge
        | ErrorCode::TotalQuotaLocked
        | ErrorCode::Unknown => Decision::Stop(StopReason::Refused(code.clone())),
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
        let gone = Interruption::Disconnected(DisconnectReason::Unknown);
        assert_eq!(decide(&gone), Decision::Stop(StopReason::UnknownCause));
    }

    /// F623: the side that refuses says which one is to update.
    #[test]
    fn the_side_to_update_is_known() {
        let stopped = |error: &ConnectError| decide(&Interruption::from(error));
        let unsupported =
            |outdated, server| Decision::Stop(StopReason::UnsupportedVersion { outdated, server });
        assert_eq!(
            stopped(&ConnectError::UnsupportedVersion { server: 9 }),
            unsupported(Outdated::Server, 9)
        );
        let refused = ErrorCode::UnsupportedVersion { server_version: 99 };
        assert_eq!(
            stopped(&ConnectError::Rejected(refused)),
            unsupported(Outdated::Client, 99)
        );
    }
}

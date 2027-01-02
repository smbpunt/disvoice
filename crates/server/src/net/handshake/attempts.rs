//! The per-IP attempt limit seen from the opening of a session: an attempt
//! opened before any verification, then settled by its outcome.

use std::net::IpAddr;

use disvoice_protocol::ErrorCode;
use tokio::sync::oneshot;

use crate::net::{AttemptEvent, Context, internal};

/// Opens an attempt with the limiter, before any verification.
pub(super) async fn begin_attempt(context: &Context, ip: IpAddr) -> Result<(), ErrorCode> {
    let (reply, verdict) = oneshot::channel();
    let event = AttemptEvent::Begin { ip, reply };
    context.attempts.send(event).await.map_err(internal)?;
    match verdict.await.map_err(internal)? {
        Ok(()) => Ok(()),
        Err(retry_after_secs) => Err(ErrorCode::TooManyAttempts { retry_after_secs }),
    }
}

/// Reports the outcome of a step to the limiter; `opened` indicates whether an
/// attempt was opened by `begin_attempt`.
pub(super) async fn settle_attempt(
    context: &Context,
    ip: IpAddr,
    error: Option<&ErrorCode>,
    opened: bool,
) {
    let suspicious = error.is_some_and(counts_as_failure);
    let event = match (opened, suspicious) {
        (true, true) | (false, false) => return,
        (true, false) => AttemptEvent::Forgive { ip },
        (false, true) => AttemptEvent::Fail { ip },
    };
    if context.attempts.send(event).await.is_err() {
        tracing::warn!("attempt limiter stopped");
    }
}

/// Errors that count towards the per-IP attempt limit: those of a
/// client that tries to guess or sends anything. Entering nothing
/// is not an intrusion attempt (F67).
fn counts_as_failure(error: &ErrorCode) -> bool {
    match error {
        ErrorCode::AuthenticationFailed
        | ErrorCode::WrongPassword
        | ErrorCode::MalformedMessage
        | ErrorCode::UnsupportedRequest
        | ErrorCode::AuthRequired
        | ErrorCode::HandshakeTimeout => true,
        ErrorCode::UnsupportedVersion { .. }
        | ErrorCode::PasswordRequired
        | ErrorCode::AlreadyAuthenticated
        | ErrorCode::NicknameTaken
        | ErrorCode::Banned { .. }
        | ErrorCode::ServerFull
        | ErrorCode::TooManyAttempts { .. }
        | ErrorCode::Forbidden
        | ErrorCode::NotFound
        | ErrorCode::InvalidState
        | ErrorCode::InvalidAdminToken
        | ErrorCode::InvalidConfig { .. }
        | ErrorCode::ConfigConflict { .. }
        | ErrorCode::DeletionsNotAllowed
        | ErrorCode::ConfigTooLarge
        | ErrorCode::ShareLimitReached
        | ErrorCode::WebcamLimitReached
        | ErrorCode::ReactionLimitReached
        | ErrorCode::PinLimitReached
        | ErrorCode::RoleCycle
        | ErrorCode::ChannelWouldOpen
        | ErrorCode::ConfirmationRequired { .. }
        | ErrorCode::HoldsHiddenChannel
        | ErrorCode::ChannelWouldBeHidden
        | ErrorCode::FilesNotAllowed
        | ErrorCode::FileTooLarge { .. }
        | ErrorCode::StorageQuotaReached { .. }
        | ErrorCode::TooManyUploads
        | ErrorCode::UnknownUpload
        | ErrorCode::UploadIncomplete
        | ErrorCode::GifLibraryDisabled
        | ErrorCode::NotAGif
        | ErrorCode::TotalQuotaLocked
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
        | ErrorCode::Internal
        | ErrorCode::Unknown => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guessing_errors_count_as_failures() {
        assert!(counts_as_failure(&ErrorCode::WrongPassword));
        assert!(!counts_as_failure(&ErrorCode::PasswordRequired));
        assert!(counts_as_failure(&ErrorCode::AuthenticationFailed));
        assert!(!counts_as_failure(&ErrorCode::NicknameTaken));
        assert!(!counts_as_failure(&ErrorCode::ServerFull));
    }
}

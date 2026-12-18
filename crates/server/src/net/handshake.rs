//! Opening of a session: challenge, authentication, registration in the registry.

use std::net::IpAddr;
use std::time::Duration;

use disvoice_protocol::{
    Challenge, ClientMessage, ErrorCode, FileToken, Nickname, OnlineUser, PROTOCOL_VERSION,
    PublicKey, RequestId, ServerMessage, ServerPassword, Signature, Status, Welcome,
};
use tokio::sync::{mpsc, oneshot};

use super::transport::{Incoming, Ws, receive_auth, send};
use super::{AttemptEvent, Context, internal};
use crate::auth::login::{LoggedIn, LoginError, LoginRequest, login};
use crate::auth::password::{self, PasswordCheck};
use crate::auth::signature::verify_challenge;
use crate::config::MaxUsers;
use crate::hub::{NicknameRevision, OUTBOX_CAPACITY, OnlineSession, Outbox, Ticket};
use crate::random;
use crate::rights::Viewer;
use crate::server_info::{ServerSettings, SettingsStore};

/// Delay given to the client to answer the challenge.
const AUTH_TIMEOUT: Duration = Duration::from_secs(10);

/// Authenticated session registered in the registry.
pub(crate) struct Authenticated {
    /// Connected user.
    pub(crate) user: LoggedIn,
    /// Number of the session in the registry.
    pub(crate) serial: u64,
    /// Messages to send to the client.
    pub(crate) outbox: mpsc::Receiver<ServerMessage>,
}

/// Fields of the `auth` message.
struct AuthRequest {
    protocol_version: u32,
    public_key: PublicKey,
    nickname: Nickname,
    password: Option<ServerPassword>,
    signature: Signature,
    /// Status of the session from its opening (F287).
    status: Status,
}

/// Runs the authentication. On failure, the error is sent to the
/// client and `None` is returned: all that remains is to close.
pub(crate) async fn run(context: &Context, ws: &mut Ws, ip: IpAddr) -> Option<Authenticated> {
    let (request_id, result) = authenticate(context, ws, ip).await?;
    match result {
        Ok(authenticated) => Some(authenticated),
        Err(error) => {
            let _ = send(ws, &ServerMessage::Error { request_id, error }).await;
            None
        }
    }
}

/// Opens an attempt with the limiter, before any verification.
async fn begin_attempt(context: &Context, ip: IpAddr) -> Result<(), ErrorCode> {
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
async fn settle_attempt(context: &Context, ip: IpAddr, error: Option<&ErrorCode>, opened: bool) {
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

/// Result of the authentication, with the number of the `auth` request.
type Outcome = (Option<RequestId>, Result<Authenticated, ErrorCode>);

/// `None`: the client closed the connection without saying anything.
async fn authenticate(context: &Context, ws: &mut Ws, ip: IpAddr) -> Option<Outcome> {
    let (settings, challenge) = match prepare(context).await {
        Ok(prepared) => prepared,
        Err(error) => return Some((None, Err(error))),
    };
    let hello = ServerMessage::Hello {
        protocol_version: PROTOCOL_VERSION,
        server_name: settings.name.clone(),
        access: password::access(settings.password.as_ref()),
        challenge,
    };
    send(ws, &hello).await.ok()?;
    match read_auth(ws).await? {
        FirstFrame::Auth(request_id, request) => {
            if let Err(error) = begin_attempt(context, ip).await {
                return Some((Some(request_id), Err(error)));
            }
            let result = admit(context, ws, &settings, &challenge, request).await;
            settle_attempt(context, ip, result.as_ref().err(), true).await;
            Some((Some(request_id), result))
        }
        FirstFrame::OtherVersion(request_id) => {
            Some((Some(request_id), Err(other_version(context, ip).await)))
        }
        FirstFrame::Refused(request_id, error) => {
            settle_attempt(context, ip, Some(&error), false).await;
            Some((request_id, Err(error)))
        }
    }
}

/// Refusal of an `auth` of another version, unreadable in this one: the
/// attempt is opened first, as for a readable `auth` (a blocked address
/// gets `too_many_attempts`), then counted like `malformed_message`,
/// whatever version it claims.
async fn other_version(context: &Context, ip: IpAddr) -> ErrorCode {
    if let Err(error) = begin_attempt(context, ip).await {
        return error;
    }
    settle_attempt(context, ip, Some(&ErrorCode::MalformedMessage), true).await;
    ErrorCode::UnsupportedVersion {
        server_version: PROTOCOL_VERSION,
    }
}

/// What the first frame of a session says.
enum FirstFrame {
    /// A readable `auth`.
    Auth(RequestId, AuthRequest),
    /// An `auth` of another protocol version, unreadable in this one.
    OtherVersion(RequestId),
    /// Anything else, refused before an attempt is opened.
    Refused(Option<RequestId>, ErrorCode),
}

async fn prepare(context: &Context) -> Result<(ServerSettings, Challenge), ErrorCode> {
    let settings = context
        .database
        .call(|store| store.server_settings())
        .await
        .map_err(internal)?
        .map_err(internal)?;
    let challenge = random::challenge().map_err(internal)?;
    Ok((settings, challenge))
}

/// Waits for the `auth` message, the only one accepted before authentication.
async fn read_auth(ws: &mut Ws) -> Option<FirstFrame> {
    let frame = match tokio::time::timeout(AUTH_TIMEOUT, receive_auth(ws)).await {
        Err(_) => return Some(FirstFrame::Refused(None, ErrorCode::HandshakeTimeout)),
        Ok(Err(request_id)) => return Some(FirstFrame::OtherVersion(request_id)),
        Ok(Ok(Incoming::Closed)) => return None,
        Ok(Ok(Incoming::Malformed)) => {
            return Some(FirstFrame::Refused(None, ErrorCode::MalformedMessage));
        }
        Ok(Ok(Incoming::Frame(frame))) => frame,
    };
    let ClientMessage::Auth {
        protocol_version,
        public_key,
        nickname,
        password,
        signature,
        status,
    } = frame.message
    else {
        let error = ErrorCode::AuthRequired;
        return Some(FirstFrame::Refused(Some(frame.request_id), error));
    };
    let request = AuthRequest {
        protocol_version,
        public_key,
        nickname,
        password,
        signature,
        status,
    };
    Some(FirstFrame::Auth(frame.request_id, request))
}

/// Verifies identity, password and nickname, registers the session and
/// sends `welcome`.
async fn admit(
    context: &Context,
    ws: &mut Ws,
    settings: &ServerSettings,
    challenge: &Challenge,
    request: AuthRequest,
) -> Result<Authenticated, ErrorCode> {
    if request.protocol_version != PROTOCOL_VERSION {
        return Err(ErrorCode::UnsupportedVersion {
            server_version: PROTOCOL_VERSION,
        });
    }
    verify_challenge(&request.public_key, challenge, &request.signature)
        .map_err(|_| ErrorCode::AuthenticationFailed)?;
    check_password(settings, request.password).await?;
    // Drawn before registration, so a failure leaves nothing to undo; given
    // to the registry before `welcome`, so that it is known when the client
    // uses it (F231).
    let file_token = random::file_token().map_err(internal)?;
    let (mut user, revision) = log_in(context, request.public_key, request.nickname).await?;
    let joining = (revision, settings.max_users, file_token, request.status);
    let (ticket, outbox) = register(context, &mut user, joining).await?;
    let viewer = Viewer::new(user.role, user.history_floor);
    // Read after registration: a later change arrives through broadcast.
    let server = crate::view::snapshot_for(context, user.user_id, viewer, ticket.users).await;
    let server = match server {
        Ok(server) => server,
        Err(error) => {
            // Registry stopped: the session is no longer there anyway.
            let _ = context.hub.leave(user.user_id, ticket.serial).await;
            return Err(error);
        }
    };
    let welcome = ServerMessage::Welcome(Welcome {
        user_id: user.user_id,
        nickname: user.nickname.clone(),
        role: user.role,
        server,
        file_token,
    });
    if send(ws, &welcome).await.is_err() {
        let _ = context.hub.leave(user.user_id, ticket.serial).await;
        return Err(ErrorCode::Internal);
    }
    Ok(Authenticated {
        user,
        serial: ticket.serial,
        outbox,
    })
}

/// Registers the session in the registry with its file token; refuses if the
/// server is full. The limit is the one read from the database for this
/// connection: it changes live. A rename written since the login read the
/// nickname is caught up by the registry, and `user` takes it (F279). Once
/// admitted, the number of members read by the login goes to the others if
/// it grew (F314), even for a session opened `invisible` (S12).
async fn register(
    context: &Context,
    user: &mut LoggedIn,
    (revision, max_users, file_token, status): (NicknameRevision, MaxUsers, FileToken, Status),
) -> Result<(Ticket, mpsc::Receiver<ServerMessage>), ErrorCode> {
    let (outbox, receiver): (Outbox, _) = mpsc::channel(OUTBOX_CAPACITY);
    let user_info = OnlineUser {
        user_id: user.user_id,
        nickname: user.nickname.clone(),
        role: user.role,
        status,
        // Provisional (T101): pictures come with T108.
        avatar: None,
    };
    let session = OnlineSession {
        nickname_revision: revision,
        ..OnlineSession::new(user_info, user.history_floor)
    };
    let ticket = context
        .hub
        .join(session, outbox, max_users)
        .await
        .map_err(internal)?
        .map_err(|_| ErrorCode::ServerFull)?;
    user.nickname = ticket.nickname.clone();
    // Only once admitted: a refused connection announces nothing (F314).
    let announced = context.hub.announce_members(user.members, user.user_id);
    if let Err(error) = announced.await {
        let _ = context.hub.leave(user.user_id, ticket.serial).await;
        return Err(internal(error));
    }
    let opened = context
        .hub
        .open_files(user.user_id, ticket.serial, file_token)
        .await;
    if let Err(error) = opened {
        let _ = context.hub.leave(user.user_id, ticket.serial).await;
        return Err(internal(error));
    }
    Ok((ticket, receiver))
}

/// Argon2 is expensive: the verification goes through the blocking pool.
async fn check_password(
    settings: &ServerSettings,
    given: Option<ServerPassword>,
) -> Result<(), ErrorCode> {
    let digest = settings.password.clone();
    let check =
        tokio::task::spawn_blocking(move || password::check(digest.as_ref(), given.as_ref()))
            .await
            .map_err(internal)?;
    match check {
        PasswordCheck::Granted => Ok(()),
        PasswordCheck::Missing => Err(ErrorCode::PasswordRequired),
        PasswordCheck::Wrong => Err(ErrorCode::WrongPassword),
    }
}

/// Logs the identity in, with the number of the nickname it read.
async fn log_in(
    context: &Context,
    public_key: PublicKey,
    nickname: Nickname,
) -> Result<(LoggedIn, NicknameRevision), ErrorCode> {
    let request = LoginRequest {
        public_key,
        nickname,
        now: context.clock.now(),
    };
    let revisions = context.hub.nickname_revisions();
    let (result, revision) = context
        .database
        .call(move |store| (login(store, &request), revisions.next()))
        .await
        .map_err(internal)?;
    let user = result.map_err(|error| match error {
        LoginError::NicknameTaken => ErrorCode::NicknameTaken,
        LoginError::Banned(expiry) => ErrorCode::Banned { expiry },
        LoginError::Store(error) => internal(error),
    })?;
    Ok((user, revision))
}

/// Errors that count towards the per-IP attempt limit: those of a
/// client that tries to guess or sends anything. Entering nothing
/// is not an intrusion attempt (F67).
fn counts_as_failure(error: &ErrorCode) -> bool {
    match error {
        ErrorCode::AuthenticationFailed
        | ErrorCode::WrongPassword
        | ErrorCode::MalformedMessage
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
        | ErrorCode::TotalQuotaLocked
        | ErrorCode::ProfilePartDisabled
        | ErrorCode::AvatarTooLarge { .. }
        | ErrorCode::NotAnImage
        | ErrorCode::Internal => false,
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

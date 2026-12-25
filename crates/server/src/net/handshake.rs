//! Opening of a session: challenge, authentication, registration in the registry.

use std::net::IpAddr;
use std::time::Duration;

use disvoice_protocol::{
    Challenge, ClientMessage, ErrorCode, Nickname, PROTOCOL_VERSION, PublicKey, RequestId,
    ServerMessage, ServerPassword, Signature, Status,
};
use tokio::sync::mpsc;

mod attempts;
mod entry;
mod password;

use super::transport::{FirstReceived, Incoming, Ws, receive_first, send};
use super::{Context, internal};
use crate::auth::login::LoggedIn;
use crate::auth::password::access;
use crate::auth::signature::verify_challenge;
use crate::random;
use crate::server_info::{ServerSettings, SettingsStore};
use attempts::{begin_attempt, settle_attempt};
use entry::enter;
use password::check_password;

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
    /// Frame of the client read before `welcome`, while its password waited
    /// for its turn: the first one the session handles.
    pub(crate) early: Option<Incoming>,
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
        access: access(settings.password.as_ref()),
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
    let frame = match tokio::time::timeout(AUTH_TIMEOUT, receive_first(ws)).await {
        Err(_) => return Some(FirstFrame::Refused(None, ErrorCode::HandshakeTimeout)),
        Ok(FirstReceived::OtherVersion(request_id)) => {
            return Some(FirstFrame::OtherVersion(request_id));
        }
        Ok(FirstReceived::Closed) => return None,
        Ok(FirstReceived::Malformed) => {
            return Some(FirstFrame::Refused(None, ErrorCode::MalformedMessage));
        }
        Ok(FirstReceived::Frame(frame)) => frame,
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
    mut request: AuthRequest,
) -> Result<Authenticated, ErrorCode> {
    if request.protocol_version != PROTOCOL_VERSION {
        return Err(ErrorCode::UnsupportedVersion {
            server_version: PROTOCOL_VERSION,
        });
    }
    verify_challenge(&request.public_key, challenge, &request.signature)
        .map_err(|_| ErrorCode::AuthenticationFailed)?;
    let password = request.password.take();
    let early = check_password(context, ws, settings, password).await?;
    let (mut session, welcome) = enter(context, settings.max_users, request).await?;
    session.early = early;
    let user = &session.user;
    if send(ws, &welcome).await.is_err() {
        let _ = context.hub.leave(user.user_id, session.serial).await;
        return Err(ErrorCode::Internal);
    }
    // Connected under a visible status: the readings kept back while
    // invisible go out (F328, F286 extended).
    crate::direct::publish_kept_reads(context, user.user_id).await;
    // Voice stopped: so is the server.
    let _ = context.voice.tell_watchers(user.user_id).await;
    Ok(session)
}

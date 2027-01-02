//! Opening of a session: challenge, authentication, registration in the registry.

use std::net::IpAddr;
use std::time::Duration;

use disvoice_protocol::{
    AuthRequest, AvatarId, Challenge, ClientMessage, ErrorCode, FileToken, Nickname, OnlineUser,
    PROTOCOL_VERSION, PublicKey, RequestId, ServerMessage, ServerPassword, Status, Welcome,
    is_accepted_version,
};
use tokio::sync::mpsc;

mod attempts;

use super::transport::{Incoming, Ws, receive_auth, send};
use super::{Context, internal};
use crate::auth::login::{LoggedIn, LoginError, LoginRequest, login};
use crate::auth::password::{self, PasswordCheck};
use crate::auth::signature::verify_challenge;
use crate::config::MaxUsers;
use crate::hub::{JoinRefused, OUTBOX_CAPACITY, OnlineSession, Outbox, ProfileRevision, Ticket};
use crate::profile::AvatarReader;
use crate::random;
use crate::server_info::{MAX_SNAPSHOT_PLAYBACKS, ServerSettings, SettingsStore};
use attempts::{begin_attempt, settle_attempt};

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
        FirstFrame::Outdated(request_id) => {
            Some((Some(request_id), Err(outdated(context, ip).await)))
        }
        FirstFrame::Refused(request_id, error) => {
            settle_attempt(context, ip, Some(&error), false).await;
            Some((request_id, Err(error)))
        }
    }
}

/// Refusal of an `auth` of a version no longer accepted, unreadable here: the
/// attempt is opened first, as for a readable `auth` (a blocked address
/// gets `too_many_attempts`), then counted like `malformed_message`,
/// whatever version it claims.
async fn outdated(context: &Context, ip: IpAddr) -> ErrorCode {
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
    /// An `auth` of a protocol version no longer accepted, unreadable here.
    Outdated(RequestId),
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
        Ok(Err(request_id)) => return Some(FirstFrame::Outdated(request_id)),
        Ok(Ok(Incoming::Closed)) => return None,
        Ok(Ok(Incoming::Unreadable(frame))) => {
            // Whatever it is: only `auth` is expected.
            let error = ErrorCode::MalformedMessage;
            return Some(FirstFrame::Refused(frame.request_id, error));
        }
        Ok(Ok(Incoming::Frame(frame))) => frame,
    };
    let ClientMessage::Auth(request) = frame.message else {
        let error = ErrorCode::AuthRequired;
        return Some(FirstFrame::Refused(Some(frame.request_id), error));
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
    if !is_accepted_version(request.protocol_version) {
        return Err(ErrorCode::UnsupportedVersion {
            server_version: PROTOCOL_VERSION,
        });
    }
    let certificate = context.music.certificate();
    verify_challenge(
        &request.public_key,
        challenge,
        certificate,
        &request.signature,
    )
    .map_err(|_| ErrorCode::AuthenticationFailed)?;
    check_password(settings, request.password.take()).await?;
    let (session, welcome) = enter(context, settings.max_users, request).await?;
    let user = &session.user;
    if send(ws, &welcome).await.is_err() {
        let _ = context.hub.leave(user.user_id, session.serial).await;
        return Err(ErrorCode::Internal);
    }
    // Connected under a visible status: the readings kept back while
    // invisible go out (F328, F286 extended).
    crate::direct::publish_kept_reads(context, user.user_id).await;
    // More may play than a `welcome` holds. Playback stopped: so is the server.
    if let ServerMessage::Welcome(welcome) = &welcome
        && welcome.server.playbacks.len() >= MAX_SNAPSHOT_PLAYBACKS
    {
        // What changes since it was read is told after it.
        let _ = context.playback.tell_all(user.user_id, Vec::new());
    }
    // Voice stopped: so is the server.
    let _ = context.voice.catch_up(user.user_id).await;
    Ok(session)
}

/// Logs the identity in, registers the session and reads its `welcome`, in
/// the turn of the announcements: none about an older setting, already under
/// way, follows a `welcome` that says the newer one (F438, F474). The
/// `welcome` is sent outside it: a slow client holds nobody up. The login
/// waits for the turn too: the roles and the ban it reads are not those of
/// before the wait.
async fn enter(
    context: &Context,
    max_users: MaxUsers,
    request: AuthRequest,
) -> Result<(Authenticated, ServerMessage), ErrorCode> {
    // Drawn before registration, so a failure leaves nothing to undo; given
    // to the registry before `welcome`, so that it is known when the client
    // uses it (F231).
    let file_token = random::file_token().map_err(internal)?;
    let read = async {
        let (mut user, avatar, revision) =
            log_in(context, request.public_key, request.nickname).await?;
        let joining = Joining {
            revision,
            avatar,
            max_users,
            file_token,
            status: request.status,
        };
        let (ticket, outbox) = register(context, &mut user, joining).await?;
        let serial = ticket.serial;
        let welcome = welcome(context, &user, ticket, file_token).await?;
        let session = Authenticated {
            user,
            serial,
            outbox,
        };
        Ok((session, welcome))
    };
    let turn = &context.announcements;
    turn.in_turn(read, async |entered| Ok(entered)).await
}

/// `welcome` of a registered session, with the view read after its
/// registration: a later change arrives through broadcast. On failure, the
/// session leaves the registry.
async fn welcome(
    context: &Context,
    user: &LoggedIn,
    ticket: Ticket,
    file_token: FileToken,
) -> Result<ServerMessage, ErrorCode> {
    let direct = crate::direct::welcome_parts(context, user.user_id).await;
    // Last: the clocks of what plays run from the moment it is read.
    let server = crate::view::snapshot_for(context, (user.user_id, None), ticket.users).await;
    let (server, (direct_policy, blocked)) = match server.and_then(|s| Ok((s, direct?))) {
        Ok(read) => read,
        Err(error) => {
            // Registry stopped: the session is no longer there anyway.
            let _ = context.hub.leave(user.user_id, ticket.serial).await;
            return Err(error);
        }
    };
    Ok(ServerMessage::Welcome(Welcome {
        user_id: user.user_id,
        nickname: user.nickname.clone(),
        server,
        file_token,
        direct_policy,
        blocked,
    }))
}

impl From<JoinRefused> for ErrorCode {
    fn from(refused: JoinRefused) -> Self {
        match refused {
            JoinRefused::Full(_) => ErrorCode::ServerFull,
            JoinRefused::Unknown => internal(refused),
        }
    }
}

/// Registers the session in the registry with its file token; refuses if the
/// server is full. The limit is the one read from the database for this
/// connection: it changes live. A rename or a picture written since the
/// login read them is caught up by the registry, and `user` takes the
/// nickname (F279). Once
/// admitted, the number of members read by the login goes to the others if
/// it grew (F314), even for a session opened `invisible` (S12).
async fn register(
    context: &Context,
    user: &mut LoggedIn,
    joining: Joining,
) -> Result<(Ticket, mpsc::Receiver<ServerMessage>), ErrorCode> {
    let Joining {
        revision,
        avatar,
        max_users,
        file_token,
        status,
    } = joining;
    let (outbox, receiver): (Outbox, _) = mpsc::channel(OUTBOX_CAPACITY);
    let user_info = OnlineUser {
        user_id: user.user_id,
        nickname: user.nickname.clone(),
        standing: user.standing.clone(),
        status,
        avatar,
    };
    let session = OnlineSession {
        nickname_revision: revision,
        avatar_revision: revision,
        ..OnlineSession::new(user_info)
    };
    let ticket = context
        .hub
        .join(session, outbox, max_users)
        .await
        .map_err(internal)??;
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

/// What a session joins with.
struct Joining {
    /// Number of the profile read by its login.
    revision: ProfileRevision,
    /// Its picture, read by its login.
    avatar: Option<AvatarId>,
    /// Limit of users read for this connection.
    max_users: MaxUsers,
    /// Its file token.
    file_token: FileToken,
    /// Its status.
    status: Status,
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

/// Logs the identity in, with its picture and the number of the nickname
/// and picture it read.
async fn log_in(
    context: &Context,
    public_key: PublicKey,
    nickname: Nickname,
) -> Result<(LoggedIn, Option<AvatarId>, ProfileRevision), ErrorCode> {
    let request = LoginRequest {
        public_key,
        nickname,
        now: context.clock.now(),
    };
    let revisions = context.hub.profile_revisions();
    let (result, revision) = context
        .database
        .call(move |store| {
            let logged = login(store, &request).and_then(|user| {
                let avatar = store.avatar_of(user.user_id).map_err(LoginError::Store)?;
                Ok((user, avatar))
            });
            (logged, revisions.next())
        })
        .await
        .map_err(internal)?;
    let (user, avatar) = result.map_err(|error| match error {
        LoginError::NicknameTaken => ErrorCode::NicknameTaken,
        LoginError::Banned(expiry) => ErrorCode::Banned { expiry },
        LoginError::Store(error) => internal(error),
    })?;
    Ok((user, avatar, revision))
}

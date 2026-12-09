//! Ouverture d'une session : défi, authentification, inscription au registre.

use std::net::IpAddr;
use std::time::Duration;

use disvoice_protocol::{
    Challenge, ClientMessage, ErrorCode, Nickname, OnlineUser, PROTOCOL_VERSION, PublicKey,
    RequestId, ServerMessage, ServerPassword, Signature,
};
use tokio::sync::{mpsc, oneshot};

use super::transport::{Incoming, Ws, receive, send};
use super::{AttemptEvent, Context, internal};
use crate::auth::login::{LoggedIn, LoginError, LoginRequest, login};
use crate::auth::password::{self, PasswordCheck};
use crate::auth::signature::verify_challenge;
use crate::config::MaxUsers;
use crate::hub::{OUTBOX_CAPACITY, OnlineSession, Outbox, Ticket};
use crate::random;
use crate::rights::Viewer;
use crate::server_info::{ServerSettings, SettingsStore};

/// Délai laissé au client pour répondre au défi.
const AUTH_TIMEOUT: Duration = Duration::from_secs(10);

/// Session authentifiée et inscrite au registre.
pub(crate) struct Authenticated {
    /// Utilisateur connecté.
    pub(crate) user: LoggedIn,
    /// Numéro de la session dans le registre.
    pub(crate) serial: u64,
    /// Messages à envoyer au client.
    pub(crate) outbox: mpsc::Receiver<ServerMessage>,
}

/// Champs du message `auth`.
struct AuthRequest {
    protocol_version: u32,
    public_key: PublicKey,
    nickname: Nickname,
    password: Option<ServerPassword>,
    signature: Signature,
}

/// Déroule l'authentification. En cas d'échec, l'erreur est envoyée au
/// client et `None` est rendu : il ne reste qu'à fermer.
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

/// Ouvre une tentative auprès du limiteur, avant toute vérification.
async fn begin_attempt(context: &Context, ip: IpAddr) -> Result<(), ErrorCode> {
    let (reply, verdict) = oneshot::channel();
    let event = AttemptEvent::Begin { ip, reply };
    context.attempts.send(event).await.map_err(internal)?;
    match verdict.await.map_err(internal)? {
        Ok(()) => Ok(()),
        Err(retry_after_secs) => Err(ErrorCode::TooManyAttempts { retry_after_secs }),
    }
}

/// Signale au limiteur l'issue d'une étape ; `opened` indique si une
/// tentative a été ouverte par `begin_attempt`.
async fn settle_attempt(context: &Context, ip: IpAddr, error: Option<&ErrorCode>, opened: bool) {
    let suspicious = error.is_some_and(counts_as_failure);
    let event = match (opened, suspicious) {
        (true, true) | (false, false) => return,
        (true, false) => AttemptEvent::Forgive { ip },
        (false, true) => AttemptEvent::Fail { ip },
    };
    if context.attempts.send(event).await.is_err() {
        tracing::warn!("limiteur de tentatives arrêté");
    }
}

/// Résultat de l'authentification, avec le numéro de la requête `auth`.
type Outcome = (Option<RequestId>, Result<Authenticated, ErrorCode>);

/// `None` : le client a fermé la connexion sans rien dire.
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
        Ok((request_id, request)) => {
            if let Err(error) = begin_attempt(context, ip).await {
                return Some((Some(request_id), Err(error)));
            }
            let result = admit(context, ws, &settings, &challenge, request).await;
            settle_attempt(context, ip, result.as_ref().err(), true).await;
            Some((Some(request_id), result))
        }
        Err((request_id, error)) => {
            settle_attempt(context, ip, Some(&error), false).await;
            Some((request_id, Err(error)))
        }
    }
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

/// Attend le message `auth`, seul accepté avant l'authentification.
async fn read_auth(
    ws: &mut Ws,
) -> Option<Result<(RequestId, AuthRequest), (Option<RequestId>, ErrorCode)>> {
    let frame = match tokio::time::timeout(AUTH_TIMEOUT, receive(ws)).await {
        Err(_) => return Some(Err((None, ErrorCode::HandshakeTimeout))),
        Ok(Incoming::Closed) => return None,
        Ok(Incoming::Malformed) => return Some(Err((None, ErrorCode::MalformedMessage))),
        Ok(Incoming::Frame(frame)) => frame,
    };
    let ClientMessage::Auth {
        protocol_version,
        public_key,
        nickname,
        password,
        signature,
    } = frame.message
    else {
        return Some(Err((Some(frame.request_id), ErrorCode::AuthRequired)));
    };
    let request = AuthRequest {
        protocol_version,
        public_key,
        nickname,
        password,
        signature,
    };
    Some(Ok((frame.request_id, request)))
}

/// Vérifie l'identité, le mot de passe et le pseudo, inscrit la session et
/// envoie `welcome`.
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
    let user = log_in(context, request.public_key, request.nickname).await?;
    let (ticket, outbox) = register(context, &user, settings.max_users).await?;
    let viewer = Viewer::new(user.role, user.history_floor);
    // Lu après l'inscription : un changement ultérieur arrive par diffusion.
    let server = crate::view::snapshot_for(context, user.user_id, viewer, ticket.users).await;
    let server = match server {
        Ok(server) => server,
        Err(error) => {
            // Registre arrêté : la session n'y est plus de toute façon.
            let _ = context.hub.leave(user.user_id, ticket.serial).await;
            return Err(error);
        }
    };
    let welcome = ServerMessage::Welcome {
        user_id: user.user_id,
        role: user.role,
        server,
    };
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

/// Inscrit la session au registre ; refuse si le serveur est plein. La
/// limite est celle lue en base pour cette connexion : elle change à chaud.
async fn register(
    context: &Context,
    user: &LoggedIn,
    max_users: MaxUsers,
) -> Result<(Ticket, mpsc::Receiver<ServerMessage>), ErrorCode> {
    let (outbox, receiver): (Outbox, _) = mpsc::channel(OUTBOX_CAPACITY);
    let user_info = OnlineUser {
        user_id: user.user_id,
        nickname: user.nickname.clone(),
        role: user.role,
    };
    let session = OnlineSession::new(user_info, user.history_floor);
    let ticket = context
        .hub
        .join(session, outbox, max_users)
        .await
        .map_err(internal)?
        .map_err(|_| ErrorCode::ServerFull)?;
    Ok((ticket, receiver))
}

/// Argon2 coûte cher : la vérification passe dans le pool bloquant.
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

async fn log_in(
    context: &Context,
    public_key: PublicKey,
    nickname: Nickname,
) -> Result<LoggedIn, ErrorCode> {
    let request = LoginRequest {
        public_key,
        nickname,
        now: context.clock.now(),
    };
    let result = context
        .database
        .call(move |store| login(store, &request))
        .await
        .map_err(internal)?;
    result.map_err(|error| match error {
        LoginError::NicknameTaken => ErrorCode::NicknameTaken,
        LoginError::Banned(expiry) => ErrorCode::Banned { expiry },
        LoginError::Store(error) => internal(error),
    })
}

/// Erreurs qui comptent dans la limite de tentatives par IP : celles d'un
/// client qui essaie de deviner ou envoie n'importe quoi. Ne rien saisir
/// n'est pas une tentative d'intrusion (F67).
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

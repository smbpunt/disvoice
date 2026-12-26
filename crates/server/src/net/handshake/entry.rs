//! Entry of an authenticated session: login of the identity, registration in
//! the registry, `welcome`.

use disvoice_protocol::{
    AuthRequest, AvatarId, ErrorCode, FileToken, Nickname, OnlineUser, PublicKey, ServerMessage,
    Status, Welcome,
};
use tokio::sync::mpsc;

use super::Authenticated;
use crate::auth::login::{LoggedIn, LoginError, LoginRequest, login};
use crate::config::MaxUsers;
use crate::hub::{OUTBOX_CAPACITY, OnlineSession, Outbox, ProfileRevision, Ticket};
use crate::net::{Context, internal};
use crate::profile::AvatarReader;
use crate::random;
use crate::rights::Viewer;

/// Logs the identity in, registers the session and reads its `welcome`, in
/// the turn of the announcements: none about an older setting, already under
/// way, follows a `welcome` that says the newer one (F438, F474). The
/// `welcome` is sent outside it: a slow client holds nobody up. The login
/// waits for the turn too: the role and the ban it reads are not those of
/// before the wait.
pub(super) async fn enter(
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
            early: None,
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
    let viewer = Viewer::new(user.role, user.history_floor);
    let direct = crate::direct::welcome_parts(context, user.user_id).await;
    // Last: the clocks of what plays run from the moment it is read.
    let server = crate::view::snapshot_for(context, user.user_id, viewer, ticket.users).await;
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
        role: user.role,
        server,
        file_token,
        direct_policy,
        blocked,
    }))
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
        role: user.role,
        status,
        avatar,
    };
    let session = OnlineSession {
        nickname_revision: revision,
        avatar_revision: revision,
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

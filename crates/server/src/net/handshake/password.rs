//! The password of an opening session, checked in its turn while its
//! connection is watched.

use disvoice_protocol::{ErrorCode, ServerPassword};

use crate::auth::password::PasswordCheck;
use crate::net::transport::{Incoming, Ws, receive};
use crate::net::{Context, internal};
use crate::server_info::ServerSettings;

/// Checks the password given by the client, waiting for its turn if other
/// sessions are opening (`PasswordWork`). Returns the frame the client sent
/// meanwhile, if any.
pub(super) async fn check_password(
    context: &Context,
    ws: &mut Ws,
    settings: &ServerSettings,
    given: Option<ServerPassword>,
) -> Result<Option<Incoming>, ErrorCode> {
    let digest = settings.password.clone();
    let mut early = None;
    let left = departure(ws, &mut early);
    let checked = context.passwords.check(digest, given, left).await;
    match checked.map_err(internal)? {
        Some(PasswordCheck::Granted) => Ok(early),
        Some(PasswordCheck::Missing) => Err(ErrorCode::PasswordRequired),
        Some(PasswordCheck::Wrong) => Err(ErrorCode::WrongPassword),
        // Gone: nobody is left to read the error, and the attempt taught
        // nothing about the password, it is not counted.
        None => Err(ErrorCode::Internal),
    }
}

/// Ends when the client closes its connection. A frame it sends before
/// `welcome` is kept in `early` for its session, and ends the watch: a
/// single one is held.
async fn departure(ws: &mut Ws, early: &mut Option<Incoming>) {
    loop {
        match receive(ws).await {
            Incoming::Closed => return,
            Incoming::Pong(_) => {}
            frame @ (Incoming::Frame(_) | Incoming::Malformed) => {
                *early = Some(frame);
                return std::future::pending().await;
            }
        }
    }
}

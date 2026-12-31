//! Entry of a session in the registry.

use disvoice_protocol::{DisconnectReason, ServerMessage};
use tokio::sync::oneshot;

use super::roster::{OnlineSession, Outbox, Roster};
use super::{JoinRefused, Ticket};
use crate::config::MaxUsers;

pub(super) fn handle(
    roster: &mut Roster,
    mut session: OnlineSession,
    outbox: Outbox,
    max_users: MaxUsers,
    reply: oneshot::Sender<Result<Ticket, JoinRefused>>,
) {
    roster.catch_up_nickname(&mut session);
    roster.catch_up_avatar(&mut session);
    let user_id = session.user.user_id;
    // The roles its login read may have changed since.
    let Some((powers, standing)) = roster.standing_of(user_id) else {
        // The requester may have given up: nothing to cancel.
        let _ = reply.send(Err(JoinRefused::Unknown));
        return;
    };
    session.powers = powers;
    session.user.standing = standing;
    let nickname = session.user.nickname.clone();
    let joined = match roster.join(session, outbox, max_users) {
        Ok(joined) => joined,
        Err(full) => {
            // The requester may have given up: nothing to cancel.
            let _ = reply.send(Err(full.into()));
            return;
        }
    };
    if let Some(previous) = joined.replaced {
        let reason = DisconnectReason::SessionReplaced;
        // The old session may already be closed.
        let _ = previous.try_send(ServerMessage::Disconnected { reason });
    }
    roster.announce_join(user_id, joined.was);
    let ticket = Ticket {
        serial: joined.serial,
        users: roster.users_for(user_id),
        nickname,
    };
    if reply.send(Ok(ticket)).is_err() {
        // The requester disappeared: they will never unregister themselves.
        roster.leave(user_id, joined.serial);
    }
}

//! A member banned or unbanned, in their conversations (F332): a direct
//! message turns read only for the other member, and open again at the
//! unban; a group managed by a banned member passes to the oldest
//! participant not banned, as soon as there is one, and never back; a
//! group without any message keeps its creator, the only one who sees it
//! (F322). Nothing reaches the banned member, who is disconnected. The end
//! of a temporary ban sends nothing: the state is read again at each
//! request.

use disvoice_protocol::{
    ChannelId, ConversationChange, ConversationKind, ErrorCode, Timestamp, UserId,
};

use super::rules::successor;
use super::run;
use super::store::DirectError;
use super::updates::{announce_all, shown};
use crate::net::Context;
use crate::provisioning::Atomic;
use crate::storage::SqliteStore;

/// `user` was just banned (F332): the other member of each of their
/// direct messages receives `conversation_updated` (`state_changed`), and
/// each group they managed gets a new manager, `manager_changed` to its
/// participants. The new manager is written even while the feature is
/// disabled; only the announcement waits. The ban is already stored: a
/// failure here only goes to the log, without naming any conversation.
pub(crate) async fn banned(context: &Context, user: UserId) {
    logged(follow(context, user).await, user);
}

/// `user` was just unbanned (F332): the other member of each of their
/// direct messages receives `conversation_updated` (`state_changed`). A
/// group still managed by a banned member passes to its oldest participant
/// not banned, who may be `user`, but a manager replaced at their ban does
/// not come back. Failures go to the log, as for `banned`.
pub(crate) async fn unbanned(context: &Context, user: UserId) {
    logged(follow(context, user).await, user);
}

/// Logs a failure to follow a ban or a refusal in the conversations of
/// `user`.
pub(super) fn logged(outcome: Result<(), ErrorCode>, user: UserId) {
    if let Err(error) = outcome {
        tracing::warn!("conversations of user {user} not updated: {error:?}");
    }
}

/// The conversations of `user`, whose ban just changed, follow it: the
/// state of each direct message, the manager of each group whose manager
/// is banned.
async fn follow(context: &Context, user: UserId) -> Result<(), ErrorCode> {
    let now = context.clock.now();
    let changes = run(context, move |db| {
        db.atomically(|db| {
            let mut changes = Vec::new();
            for (channel, kind, _) in db.conversations_of(user)? {
                let change = match kind {
                    ConversationKind::Direct => ConversationChange::StateChanged,
                    ConversationKind::Group => {
                        if !renew_manager(db, channel, now)? {
                            continue;
                        }
                        ConversationChange::ManagerChanged
                    }
                };
                changes.push((channel, kind, change));
            }
            shown(db, changes, now)
        })
    })
    .await?;
    announce_all(context, user, changes).await
}

/// Gives group `channel`, whose manager is banned at `now`, to its next
/// manager (F319, F332): the oldest participant not banned, if any;
/// `false` if nothing changes.
fn renew_manager(
    db: &mut SqliteStore,
    channel: ChannelId,
    now: Timestamp,
) -> Result<bool, DirectError> {
    let head = db.head(channel)?.ok_or(DirectError::NotFound)?;
    let Some(manager) = head.manager else {
        return Ok(false);
    };
    if !db.is_banned(manager, now)? {
        return Ok(false);
    }
    match successor(&db.candidates(channel, now)?, head.written) {
        Some(successor) if successor != manager => {
            db.set_manager(channel, successor)?;
            Ok(true)
        }
        Some(_) | None => Ok(false),
    }
}

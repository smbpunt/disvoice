//! `create_group` and `rename_conversation` (F318). Nothing of a group (its
//! name, its participants) is ever written to the log.

use disvoice_protocol::{
    ChannelId, ConversationChange, ConversationKind, ConversationName, ErrorCode, GroupInvitees,
    RequestId, Role, Timestamp, UserId,
};

use super::list::announce_opened;
use super::open::respond;
use super::reach::check_reach;
use super::rules::within_group_limit;
use super::store::DirectError;
use super::updates::{allowed, announce, changed};
use super::{current_role, features, run};
use crate::net::Context;
use crate::net::dispatch::Caller;
use crate::provisioning::Atomic;
use crate::rights::direct::{self, GroupAction};
use crate::storage::SqliteStore;

/// `create_group`: in this order, the requester among the invitees (an
/// invalid frame, which the protocol cannot check), direct messages then
/// groups disabled (F340), an unknown member (`not_found`), an invitee who
/// cannot be reached (`direct_unavailable`, without saying which, F337,
/// F339), then the limit of 100 groups of the requester or of an invitee
/// (`conversation_limit_reached`), checked and written in one
/// transaction. The requester manages the group and receives
/// `conversation` after the `ack`; every other participant connected
/// receives `conversation_opened` (F318, M5).
pub(super) async fn create(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    (invitees, name): (GroupInvitees, Option<ConversationName>),
) -> Result<(), ErrorCode> {
    let creator = caller.user_id;
    let invitees = invitees.into_inner();
    if !direct::can_create_group(creator, &invitees) {
        return Err(DirectError::Malformed.into());
    }
    let role = current_role(context, caller).await?;
    let now = context.clock.now();
    let members = invitees.clone();
    let row = run(context, move |db| {
        db.atomically(|db| {
            direct::enabled(features(db)?, ConversationKind::Group)?;
            check_members(db, (creator, role), &members, now)?;
            let channel = db.insert_group(creator, &members, name.as_ref(), now)?;
            db.conversation(channel, creator, now)?
                .ok_or(DirectError::NotFound)
        })
    })
    .await?;
    let channel = row.channel;
    let responded = respond(context, creator, request_id, row).await;
    announce_quietly(context, &invitees, channel).await;
    responded
}

/// `conversation_opened` to each of `users`, whatever happens to the
/// others: the change is stored. Failures are only logged, in one line
/// that names nobody.
pub(super) async fn announce_quietly(context: &Context, users: &[UserId], channel: ChannelId) {
    let mut failed = 0;
    for user in users {
        if announce_opened(context, *user, channel).await.is_err() {
            failed += 1;
        }
    }
    if failed > 0 {
        tracing::warn!("a new conversation was not announced to {failed} participants");
    }
}

/// Every invitee exists and can be reached by the creator, of role
/// `role`, at `now`, and nobody would take part in more than 100 groups
/// (F318).
fn check_members(
    db: &SqliteStore,
    (creator, role): (UserId, Role),
    invitees: &[UserId],
    now: Timestamp,
) -> Result<(), DirectError> {
    for invitee in invitees {
        if !db.member_exists(*invitee)? {
            return Err(DirectError::NotFound);
        }
    }
    for invitee in invitees {
        check_reach(db, (creator, role), (*invitee, false), now)?;
    }
    for member in std::iter::once(&creator).chain(invitees) {
        if !within_group_limit(db.group_count(*member)?) {
            return Err(DirectError::LimitReached);
        }
    }
    Ok(())
}

/// `rename_conversation`: the manager names the group, or removes its name
/// (F318). The same name: `ack`, nothing is broadcast; otherwise
/// `conversation_updated` (`renamed`) to the participants who show it.
pub(super) async fn rename(
    context: &Context,
    caller: Caller,
    channel: ChannelId,
    name: Option<ConversationName>,
) -> Result<(), ErrorCode> {
    let manager = caller.user_id;
    let now = context.clock.now();
    let renamed = run(context, move |db| {
        db.atomically(|db| {
            let head = allowed(db, (channel, manager), GroupAction::Rename)?;
            if head.name == name {
                return Ok(None);
            }
            db.rename_group(channel, name.as_ref())?;
            Ok(Some(changed(db, channel, now)?))
        })
    })
    .await?;
    match renamed {
        Some(changed) => announce(context, changed, ConversationChange::Renamed, None).await,
        None => Ok(()),
    }
}

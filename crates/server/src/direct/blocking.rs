//! `block_user`, `unblock_user`, `fetch_blocked` and `set_direct_policy`
//! (F335, F339). Served whatever the switches of the server (F340). Nothing
//! is ever sent to the blocked member nor to anyone else: the session keeps
//! its list by the `ack`. Who blocked whom is never written to the log.

use disvoice_protocol::{
    BlockedIds, BlockedUsers, ConversationChange, ConversationKind, DirectEvent, DirectPolicy,
    ErrorCode, ProfileEvent, RequestId, ServerMessage, UserId,
};

use super::store::DirectError;
use super::updates::{announce_all, shown};
use super::{run, send_to};
use crate::hub::Scope;
use crate::members::{Reader, acquaintance_now};
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::provisioning::Atomic;
use crate::rights::{Viewer, direct};

/// `block_user`: in this order, oneself (`invalid_state`), already blocked
/// (`ack`), unknown member, or whose name the requester has no way to know
/// (`not_found`, F602), 100 blocked
/// (`block_limit_reached`), checked and written in one transaction.
pub(super) async fn block(
    context: &Context,
    caller: Caller,
    target: UserId,
) -> Result<(), ErrorCode> {
    let user = caller.user_id;
    direct::can_block(user, target)?;
    let now = context.clock.now();
    let company = context.hub.company_of(user).await.map_err(internal)?;
    run(context, move |db| {
        db.atomically(|db| {
            if db.has_blocked(user, target)? {
                return Ok(());
            }
            let viewer = Viewer::new(db.powers_now(user)?);
            let reader = Reader {
                user,
                viewer,
                company: &company,
            };
            if !acquaintance_now(db, reader, target)?.is_named() {
                return Err(DirectError::NotFound);
            }
            direct::within_block_limit(db.block_count(user)?)?;
            Ok(db.block(user, target, now)?)
        })
    })
    .await
}

/// `unblock_user`: a member not blocked, or unknown, is an `ack`.
pub(super) async fn unblock(
    context: &Context,
    caller: Caller,
    target: UserId,
) -> Result<(), ErrorCode> {
    let user = caller.user_id;
    run(context, move |db| Ok(db.unblock(user, target)?)).await
}

/// `fetch_blocked`: `blocked_users`, by nickname, to the requester alone,
/// after the `ack`. Their names stay, to unblock them; their pictures go
/// only to whoever still knows them (F602).
pub(super) async fn fetch(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
) -> Result<(), ErrorCode> {
    let user = caller.user_id;
    let company = context.hub.company_of(user).await.map_err(internal)?;
    let users = run(context, move |db| {
        let reader = Reader {
            user,
            viewer: Viewer::new(db.powers_now(user)?),
            company: &company,
        };
        let mut users = db.blocked_users(user)?;
        for blocked in &mut users {
            if !acquaintance_now(db, reader, blocked.user_id)?.is_named() {
                blocked.avatar = None;
            }
        }
        Ok(users)
    })
    .await?;
    let users = BlockedUsers::new(users).map_err(internal)?;
    send_to(
        context,
        user,
        DirectEvent::BlockedUsers { request_id, users },
    )
    .await
}

/// `set_direct_policy`: the same policy is an `ack`; otherwise
/// `profile_changed` to every session that may read the profile, so
/// that the open ones read `direct` again, and `conversation_updated` (`state_changed`) to the
/// other member of each of their direct messages, refused or open again
/// for them (F339). Their groups stay as they are.
pub(super) async fn set_policy(
    context: &Context,
    caller: Caller,
    policy: DirectPolicy,
) -> Result<(), ErrorCode> {
    let user = caller.user_id;
    let changed = run(context, move |db| Ok(db.set_direct_policy(user, policy)?)).await?;
    if !changed {
        return Ok(());
    }
    let message = ServerMessage::Profile(ProfileEvent::ProfileChanged { user_id: user });
    let broadcast = context
        .hub
        .broadcast(Scope::Card(user), message)
        .await
        .map_err(internal);
    refusal_changed(context, user).await;
    broadcast
}

/// `user` just started or stopped refusing direct messages (F339): the
/// other member of each of their direct messages receives
/// `conversation_updated` (`state_changed`), refused or open again for
/// them. Their groups do not change. Failures go to the log, as for a
/// ban.
async fn refusal_changed(context: &Context, user: UserId) {
    let now = context.clock.now();
    let followed = run(context, move |db| {
        let changes = db
            .conversations_of(user)?
            .into_iter()
            .filter(|(_, kind, _)| *kind == ConversationKind::Direct)
            .map(|(channel, kind, _)| (channel, kind, ConversationChange::StateChanged))
            .collect();
        shown(db, changes, now)
    })
    .await;
    let announced = match followed {
        Ok(changes) => announce_all(context, user, changes).await,
        Err(error) => Err(error),
    };
    super::bans::logged(announced, user);
}

/// What `welcome` says of the direct messages of `user`: their policy and
/// the members they blocked, by increasing identifier (F335, F339).
pub(crate) async fn welcome_parts(
    context: &Context,
    user: UserId,
) -> Result<(DirectPolicy, BlockedIds), ErrorCode> {
    let (policy, blocked) = run(context, move |db| {
        Ok((db.direct_policy(user)?, db.blocked_ids(user)?))
    })
    .await?;
    Ok((policy, BlockedIds::new(blocked).map_err(internal)?))
}

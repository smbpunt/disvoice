//! `block_user`, `unblock_user`, `fetch_blocked` and `set_direct_policy`
//! (F335, F339). Served whatever the switches of the server (F340). Nothing
//! is ever sent to the blocked member nor to anyone else: the session keeps
//! its list by the `ack`. Who blocked whom is never written to the log.

use disvoice_protocol::{
    BlockedIds, BlockedUsers, DirectEvent, DirectPolicy, ErrorCode, ProfileEvent, RequestId,
    ServerMessage, UserId,
};

use super::store::DirectError;
use super::{run, send_to};
use crate::hub::Scope;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::provisioning::Atomic;
use crate::rights::direct;

/// `block_user`: in this order, oneself (`invalid_state`), unknown member
/// (`not_found`), already blocked (`ack`), 100 blocked
/// (`block_limit_reached`), checked and written in one transaction.
pub(super) async fn block(
    context: &Context,
    caller: Caller,
    target: UserId,
) -> Result<(), ErrorCode> {
    let user = caller.user_id;
    direct::can_block(user, target)?;
    let now = context.clock.now();
    run(context, move |db| {
        db.atomically(|db| {
            if !db.member_exists(target)? {
                return Err(DirectError::NotFound);
            }
            if db.has_blocked(user, target)? {
                return Ok(());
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
/// after the `ack`.
pub(super) async fn fetch(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
) -> Result<(), ErrorCode> {
    let user = caller.user_id;
    let users = run(context, move |db| Ok(db.blocked_users(user)?)).await?;
    let users = BlockedUsers::new(users).map_err(internal)?;
    send_to(
        context,
        user,
        DirectEvent::BlockedUsers { request_id, users },
    )
    .await
}

/// `set_direct_policy`: the same policy is an `ack`; otherwise
/// `profile_changed` to every session, so that the open profiles read
/// `direct` again (F339). Existing conversations stay open.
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
    context
        .hub
        .broadcast(Scope::Everyone, message)
        .await
        .map_err(internal)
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

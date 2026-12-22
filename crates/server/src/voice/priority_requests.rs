//! Priority speaker requests (F429, F441): the right (`rights`), then
//! passing to the voice task, which holds the state.

use disvoice_protocol::{ErrorCode, PriorityState, Role, UserId};

use super::PriorityOrder;
use super::requests::current_role;
use crate::net::Context;
use crate::net::dispatch::Caller;
use crate::rights::authorize_priority;

/// `set_priority_speaker`: a member, `forbidden`; outside voice, or muted
/// when starting, `invalid_state`.
///
/// The right is re-verified after a start: an admin demoted in the meantime
/// loses the priority right away.
pub(crate) async fn set(
    context: &Context,
    caller: Caller,
    state: PriorityState,
) -> Result<(), ErrorCode> {
    // Role from the registry: a very recent promotion or demotion already
    // counts.
    authorize_priority(current_role(context, caller).await?)?;
    let order = PriorityOrder::Set(caller.participant(), state);
    context.voice.priority(order).await?;
    match state {
        PriorityState::Priority => {
            let role = current_role(context, caller).await?;
            role_changed(context, caller.user_id, role).await?;
            Ok(authorize_priority(role)?)
        }
        PriorityState::Normal => Ok(()),
    }
}

/// `user` now has this role: without the right, their ongoing priority ends
/// (F429). Called once the registry knows the role.
pub(crate) async fn role_changed(
    context: &Context,
    user: UserId,
    role: Role,
) -> Result<(), ErrorCode> {
    if authorize_priority(role).is_ok() {
        return Ok(());
    }
    context.voice.priority(PriorityOrder::Revoke(user)).await
}

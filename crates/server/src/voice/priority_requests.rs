//! Priority speaker requests (F429, F441), passed to the voice task, which
//! judges the right and holds the state.

use disvoice_protocol::{ErrorCode, PriorityState};

use crate::net::Context;
use crate::net::dispatch::Caller;

/// `set_priority_speaker`: a member, `forbidden`; outside voice, or muted
/// when starting, `invalid_state`.
pub(crate) async fn set(
    context: &Context,
    caller: Caller,
    state: PriorityState,
) -> Result<(), ErrorCode> {
    context.voice.priority(caller.participant(), state).await
}

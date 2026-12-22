//! Attenuation of the priority speaker, « − » and « + » of the "Server" tab
//! of the admin menu (F438). Each click asks for the step next to the value
//! the server last told; the client keeps none of its own, and the display
//! moves only when `priority_attenuation_changed` comes back.

use disvoice_protocol::{
    ClientMessage, PRIORITY_ATTENUATION_STEP_PERCENT, PriorityAttenuation, PriorityRequest,
};

use super::admin::Request;
use crate::app::intent::Step;
use crate::i18n::AdminAction;
use crate::state::ServerState;

/// Next attenuation, in steps of 10 within 0 to 100 (F437); `None` at the
/// limit.
pub(crate) fn step_attenuation(
    current: PriorityAttenuation,
    step: Step,
) -> Option<PriorityAttenuation> {
    let percent = current.percent();
    let next = match step {
        Step::Up => percent.checked_add(PRIORITY_ATTENUATION_STEP_PERCENT),
        Step::Down => percent.checked_sub(PRIORITY_ATTENUATION_STEP_PERCENT),
    }?;
    PriorityAttenuation::from_percent(next).ok()
}

/// Request of a click; nothing to send at the limit.
pub(super) fn request(state: &ServerState, step: Step) -> Option<Request> {
    let percent = step_attenuation(state.priority_attenuation(), step)?;
    let message = ClientMessage::Priority(PriorityRequest::SetPriorityAttenuation { percent });
    Some((message, AdminAction::PriorityAttenuation))
}

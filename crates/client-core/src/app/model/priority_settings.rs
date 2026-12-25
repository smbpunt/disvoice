//! Attenuation of the priority speaker, a dropdown of the "Server" tab of
//! the admin menu (F438). The client keeps no value of its own: the display
//! moves only when `priority_attenuation_changed` comes back.

use disvoice_protocol::{ClientMessage, PriorityAttenuation, PriorityRequest};

use super::admin::Request;
use crate::i18n::AdminAction;

/// Request that sets the attenuation.
pub(super) fn request(percent: PriorityAttenuation) -> Request {
    let message = ClientMessage::Priority(PriorityRequest::SetPriorityAttenuation { percent });
    (message, AdminAction::PriorityAttenuation)
}

//! Status, in English.

use disvoice_protocol::Status;

use crate::i18n::presence::PresenceLabel;

pub(crate) fn label(label: PresenceLabel) -> &'static str {
    match label {
        PresenceLabel::Status(Status::Online | Status::Unknown) => "Online",
        PresenceLabel::Status(Status::Away) => "Away",
        PresenceLabel::Status(Status::DoNotDisturb) => "Do not disturb",
        PresenceLabel::Status(Status::Invisible) => "Invisible",
        PresenceLabel::ChangeStatus => "Change status",
    }
}

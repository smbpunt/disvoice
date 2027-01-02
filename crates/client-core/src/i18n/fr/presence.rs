//! Statut, en français.

use disvoice_protocol::Status;

use crate::i18n::presence::PresenceLabel;

pub(crate) fn label(label: PresenceLabel) -> &'static str {
    match label {
        PresenceLabel::Status(Status::Online | Status::Unknown) => "En ligne",
        PresenceLabel::Status(Status::Away) => "Absent",
        PresenceLabel::Status(Status::DoNotDisturb) => "Ne pas déranger",
        PresenceLabel::Status(Status::Invisible) => "Invisible",
        PresenceLabel::ChangeStatus => "Changer de statut",
    }
}

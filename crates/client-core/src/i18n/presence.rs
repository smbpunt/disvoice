//! Status (F284, F285): the names of the four statuses and the menu of my
//! avatar.

use disvoice_protocol::Status;

use super::{Lang, en, fr};

/// Label of the status, without a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenceLabel {
    /// Name of a status (F284).
    Status(Status),
    /// Tooltip of my avatar of the bottom panel, which opens the menu.
    ChangeStatus,
}

impl PresenceLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::presence::label(self),
            Lang::En => en::presence::label(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The four statuses carry the names of the specification, in both
    /// languages.
    #[test]
    fn status_names_are_translated() {
        let names = [
            (Status::Online, "En ligne", "Online"),
            (Status::Away, "Absent", "Away"),
            (Status::DoNotDisturb, "Ne pas déranger", "Do not disturb"),
            (Status::Invisible, "Invisible", "Invisible"),
        ];
        for (status, fr, en) in names {
            assert_eq!(PresenceLabel::Status(status).text(Lang::Fr), fr);
            assert_eq!(PresenceLabel::Status(status).text(Lang::En), en);
        }
        assert_eq!(
            PresenceLabel::ChangeStatus.text(Lang::Fr),
            "Changer de statut"
        );
        assert_eq!(PresenceLabel::ChangeStatus.text(Lang::En), "Change status");
    }
}

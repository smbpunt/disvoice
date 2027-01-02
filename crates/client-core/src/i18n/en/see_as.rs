//! "See as", in English.

use disvoice_protocol::ChannelAction;

use crate::i18n::see_as::{SeeAsLabel, SeeAsPlace, SeeAsReason, SeeAsText, one_of};

pub(crate) fn label(label: SeeAsLabel) -> &'static str {
    match label {
        SeeAsLabel::Title => "See as",
        SeeAsLabel::Hint => "Nothing is changed, and nobody is told.",
        SeeAsLabel::Back => "Back to the list",
        SeeAsLabel::Channel => "Channel",
        SeeAsLabel::Subject => "Role or member",
        SeeAsLabel::SomeMember => "a member",
        SeeAsLabel::Reading => "Reading the rights…",
        SeeAsLabel::Yes => "Yes",
        SeeAsLabel::No => "No",
        SeeAsLabel::Action(action) => self::action(action),
    }
}

pub(super) fn action(action: ChannelAction) -> &'static str {
    match action {
        ChannelAction::View => "See and join",
        ChannelAction::Write => "Write",
        ChannelAction::React => "React",
        ChannelAction::SendFiles => "Send files",
        ChannelAction::MentionEveryone => "Mention everyone",
        ChannelAction::Speak => "Speak",
        ChannelAction::Share => "Share their screen",
        ChannelAction::Webcam => "Turn on their webcam",
        ChannelAction::Launch => "Play music or a video",
        ChannelAction::Control => "Control what others play",
    }
}

pub(crate) fn text(text: &SeeAsText) -> String {
    match text {
        SeeAsText::Role(name) => format!("Role: {name}"),
        SeeAsText::Failed(reason) => format!("The rights could not be read: {reason}"),
    }
}

pub(crate) fn reason(reason: &SeeAsReason) -> String {
    match reason {
        SeeAsReason::Admin => "An admin may do everything.".to_owned(),
        SeeAsReason::Thanks(role, from) => format!("Thanks to {role}, {}.", place(from)),
        SeeAsReason::Moved => "A moderator moved them into this voice channel.".to_owned(),
        SeeAsReason::Needs(roles, from) => match roles.as_slice() {
            [] => format!("Admins only, {}.", place(from)),
            roles => format!("Needs {}, {}.", one_of(roles, "or"), place(from)),
        },
        SeeAsReason::Unseen(roles, from) => match roles.as_slice() {
            [] => format!("Does not see the channel: admins only, {}.", place(from)),
            roles => {
                let roles = one_of(roles, "or");
                format!("Does not see the channel: needs {roles}, {}.", place(from))
            }
        },
        SeeAsReason::Unknown => {
            "For a reason that your version of Disvoice does not know.".to_owned()
        }
        SeeAsReason::SwitchedOff => {
            "Music and videos are switched off for the whole server.".to_owned()
        }
    }
}

fn place(place: &SeeAsPlace) -> String {
    match place {
        SeeAsPlace::Server => "set for the whole server".to_owned(),
        SeeAsPlace::Category(Some(name)) => format!("set in the category {name}"),
        SeeAsPlace::Category(None) => "set in its category".to_owned(),
        SeeAsPlace::Channel => "set in this channel".to_owned(),
    }
}

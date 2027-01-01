//! "Roles" tab of the administration, in English.

use disvoice_protocol::ServerRight;

use crate::i18n::roles::{RolesLabel, RolesText};

pub(crate) fn label(label: RolesLabel) -> &'static str {
    match label {
        RolesLabel::Tab => "Roles",
        RolesLabel::NameRule => "The name of a role has 1 to 32 characters, on one line",
        RolesLabel::Color => "Colour",
        RolesLabel::Parent => "Also has the rights of",
        RolesLabel::AdminLine => "Can do everything",
        RolesLabel::VisitorLine => "Whoever has no other role",
        RolesLabel::EveryoneLine => "What everyone starts from",
        RolesLabel::Settings => "Role settings",
        RolesLabel::DeleteHint => "Delete the role",
        RolesLabel::NoRoleChosen => "Open the settings of a role from the list.",
        RolesLabel::Rights => "Rights on the server",
        RolesLabel::Right(right) => right_label(right),
        RolesLabel::AdminRights => "This role has every right.",
        RolesLabel::Holders => "Who has this role",
        RolesLabel::Nobody => "Nobody, banned members aside.",
        RolesLabel::Everybody => "Everyone has this role.",
        RolesLabel::HoldersRead => "Reading the offline members…",
        RolesLabel::HoldersFailed => "The offline members could not be read.",
        RolesLabel::NameTaken => "another role already has this name",
        RolesLabel::TooMany => "the server already has 50 roles, the maximum",
        RolesLabel::Cycle => "the chosen role already has the rights of this one",
    }
}

fn right_label(right: ServerRight) -> &'static str {
    match right {
        ServerRight::ManageChannels => "Manage channels",
        ServerRight::ModerateMessages => "Moderate messages",
        ServerRight::ModerateVoice => "Moderate voice",
        ServerRight::ManageMembers => "Manage members",
        ServerRight::GiveRoles => "Give roles",
        ServerRight::ManageGifs => "Manage GIFs",
        ServerRight::SeeMembers => "See members and write to them",
    }
}

pub(crate) fn text(text: &RolesText) -> String {
    match text {
        RolesText::AlsoRightsOf(parent) => format!("Also has the rights of: {parent}"),
        RolesText::From(parent) => format!("comes from {parent}"),
        RolesText::VisitorRights(everyone) => {
            format!("No right of its own: a visitor has those of “{everyone}”.")
        }
    }
}

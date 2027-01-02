//! Words of the file for the roles (F618): the database writes the same ones.

use disvoice_protocol::{RoleColor, RoleKind, ServerRight};

use super::find_word;

/// Word of a color.
pub(crate) fn role_color_word(color: RoleColor) -> &'static str {
    match color {
        RoleColor::White => "white",
        RoleColor::Blue => "blue",
        RoleColor::Green => "green",
        RoleColor::Purple => "purple",
        RoleColor::Pink => "pink",
        RoleColor::Orange => "orange",
        RoleColor::Turquoise => "turquoise",
        RoleColor::Yellow => "yellow",
        RoleColor::Gray | RoleColor::Unknown => "gray",
    }
}

/// Color from its word.
pub(crate) fn role_color_from(word: &str) -> Option<RoleColor> {
    find_word(RoleColor::ALL, role_color_word, word)
}

/// Word of a right on the server.
pub(crate) fn server_right_word(right: ServerRight) -> &'static str {
    match right {
        ServerRight::ManageChannels => "manage_channels",
        ServerRight::ModerateMessages => "moderate_messages",
        ServerRight::ModerateVoice => "moderate_voice",
        ServerRight::ManageMembers => "manage_members",
        ServerRight::GiveRoles => "give_roles",
        ServerRight::ManageGifs => "manage_gifs",
        ServerRight::SeeMembers => "see_members",
    }
}

/// Right from its word.
pub(crate) fn server_right_from(word: &str) -> Option<ServerRight> {
    find_word(ServerRight::ALL, server_right_word, word)
}

/// Word of a kind of role; the file leaves that of a created one out.
pub(crate) fn role_kind_word(kind: RoleKind) -> &'static str {
    match kind {
        RoleKind::Admin => "admin",
        RoleKind::Visitor => "visitor",
        RoleKind::Everyone => "everyone",
        RoleKind::Custom => "custom",
    }
}

/// Kind from its word.
pub(crate) fn role_kind_from(word: &str) -> Option<RoleKind> {
    let kinds = [
        RoleKind::Admin,
        RoleKind::Visitor,
        RoleKind::Everyone,
        RoleKind::Custom,
    ];
    find_word(kinds, role_kind_word, word)
}

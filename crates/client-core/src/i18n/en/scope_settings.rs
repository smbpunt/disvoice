//! Settings of the server, of a category or of a channel, in English.

use crate::i18n::scope_settings::{Above, ScopeLabel, ScopeText};

pub(crate) fn label(label: ScopeLabel) -> &'static str {
    match label {
        ScopeLabel::AllChannels => "All channels",
        ScopeLabel::Starting => "Starting settings of the server",
        ScopeLabel::ServerGear => "Settings of all channels",
        ScopeLabel::CategoryGear => "Category settings",
        ScopeLabel::Who => "Who can?",
        ScopeLabel::Others => "Other settings",
        ScopeLabel::AdminsAlways => "An admin can always do everything.",
        ScopeLabel::Reading => "Reading the settings…",
        ScopeLabel::FromServer => "server",
        ScopeLabel::GiveBack(Above::Category) => "Go back to the category's value",
        ScopeLabel::GiveBack(Above::Server) => "Go back to the server's value",
        ScopeLabel::GiveAllBack(Above::Category) => "Go back to the category for everything",
        ScopeLabel::GiveAllBack(Above::Server) => "Go back to the server for everything",
    }
}

pub(crate) fn text(text: &ScopeText) -> String {
    match text {
        ScopeText::As(Above::Category, value) => format!("Same as the category ({value})"),
        ScopeText::As(Above::Server, value) => format!("Same as the server ({value})"),
        ScopeText::RoleAnd(role, others) => format!("{role} +{others}"),
        ScopeText::AlsoRightsOf(role) => format!("also has the rights of {role}"),
        ScopeText::Except(channel) => format!("Except {channel}"),
        ScopeText::ExceptSeveral(count) => format!("Except {count} channels"),
        ScopeText::GearWithOwn(gear, 1) => format!("{gear} (1 value of its own)"),
        ScopeText::GearWithOwn(gear, count) => format!("{gear} ({count} values of its own)"),
        ScopeText::Failed(reason) => format!("The settings could not be read: {reason}"),
    }
}

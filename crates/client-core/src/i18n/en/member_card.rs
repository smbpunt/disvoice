//! Card of a member, in English.

use disvoice_protocol::Role;

use crate::i18n::fr::member_card::site_name;
use crate::i18n::member_card::{CardRemoval, MemberCardLabel, MemberCardText};

pub(crate) fn label(label: MemberCardLabel) -> &'static str {
    match label {
        MemberCardLabel::Offline => "Offline",
        MemberCardLabel::Loading => "Loading the profile…",
        MemberCardLabel::Close => "Close the card",
        MemberCardLabel::EditMine => "Edit my profile",
        MemberCardLabel::AdminTitle => "ADMINISTRATION",
        MemberCardLabel::Rename => "Change the nickname",
        MemberCardLabel::Photo => "Profile picture",
        MemberCardLabel::KickHint => "Kick from the server; they can come back",
        MemberCardLabel::ClearTagline => "Clear the tagline",
        MemberCardLabel::RemoveLink => "Remove this link",
        MemberCardLabel::RemoveAvatar => "Remove the picture",
        MemberCardLabel::OpenLinkQuestion => "Open this link in your browser?",
        MemberCardLabel::Open => "Open",
        MemberCardLabel::Role(Role::Member) => "Member",
        MemberCardLabel::Role(Role::Admin) => "Admin",
        MemberCardLabel::Site(site) => site_name(site),
        MemberCardLabel::DatePattern => "%B %-d, %Y",
    }
}

pub(crate) fn text(text: &MemberCardText) -> String {
    match text {
        MemberCardText::MemberSince(date) => format!("Member since {date}"),
        MemberCardText::Messages(1) => "1 message".to_owned(),
        MemberCardText::Messages(count) => format!("{count} messages"),
        MemberCardText::Unavailable(reason) => format!("Profile unavailable: {reason}"),
        MemberCardText::ConfirmBan { nickname, duration } => {
            format!("Ban {nickname}? Duration: {duration}.")
        }
        MemberCardText::Failed { removal, reason } => match removal {
            CardRemoval::Tagline => format!("Tagline not cleared: {reason}"),
            CardRemoval::Link => format!("Link not removed: {reason}"),
            CardRemoval::Avatar => format!("Picture not removed: {reason}"),
        },
    }
}

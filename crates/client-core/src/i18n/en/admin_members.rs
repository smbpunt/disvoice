//! "Members" of the administration, in English.

use crate::app::ShownMembers;

use crate::i18n::admin_members::{Ago, MemberGroup, MembersLabel, MembersText};

pub(crate) fn label(label: MembersLabel) -> &'static str {
    match label {
        MembersLabel::Group(MemberGroup::Online) => "Online",
        MembersLabel::Group(MemberGroup::Offline) => "Offline",
        MembersLabel::Group(MemberGroup::Banned) => "Banned",
        MembersLabel::Search => "Find a member",
        MembersLabel::ClearSearch => "Clear the search",
        MembersLabel::Loading => "Loading…",
        MembersLabel::More => "See more",
        MembersLabel::Retry => "Retry",
        MembersLabel::NoMatch => "No member matches.",
        MembersLabel::NobodyOffline => "No member is offline.",
        MembersLabel::NoVisitorOffline => "No visitor is offline.",
        MembersLabel::Filter(ShownMembers::Everyone) => "Everyone",
        MembersLabel::Filter(ShownMembers::Visitors) => "Visitors",
        MembersLabel::You => "(you)",
        MembersLabel::AddRole => "Add a role",
        MembersLabel::Ban => "Ban",
        MembersLabel::LiftBan => "Lift the ban",
        MembersLabel::Forever => "Permanently",
        MembersLabel::LastAdmin => "there must be at least one admin",
    }
}

pub(crate) fn text(text: &MembersText) -> String {
    match text {
        MembersText::Group(group, count) => {
            format!("{} · {count}", label(MembersLabel::Group(*group)))
        }
        MembersText::Filter(filter, count) => {
            format!("{} · {count}", label(MembersLabel::Filter(*filter)))
        }
        MembersText::TakeRole(role) => format!("Take away the role “{role}”"),
        MembersText::Seen(ago) => seen(*ago),
        MembersText::Until(date) => format!("Until {date}"),
        MembersText::Key(start) => format!("Key {start}…"),
        MembersText::LoadFailed(reason) => format!("Member list: {reason}"),
    }
}

fn seen(ago: Ago) -> String {
    let past =
        |count: i64, unit: &str| format!("{count} {unit}{} ago", if count == 1 { "" } else { "s" });
    match ago {
        Ago::Now => "just now".to_owned(),
        Ago::Minutes(count) => past(count, "minute"),
        Ago::Hours(count) => past(count, "hour"),
        Ago::Yesterday => "yesterday".to_owned(),
        Ago::Days(count) => past(count, "day"),
        Ago::Weeks(count) => past(count, "week"),
        Ago::Months(count) => past(count, "month"),
        Ago::Years(count) => past(count, "year"),
    }
}

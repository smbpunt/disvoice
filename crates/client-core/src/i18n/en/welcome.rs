//! Home page, in English.

use chrono::Weekday;

use crate::app::HomeFigure;
use crate::app::home::live::People;
use crate::app::home::visit::{LastVisit, VisitDay};
use crate::i18n::welcome::{WelcomeLabel, WelcomeText};

pub(crate) fn label(label: WelcomeLabel) -> &'static str {
    match label {
        WelcomeLabel::Welcome => "Welcome.",
        WelcomeLabel::WhatAwaits => "Here's what's waiting for you.",
        WelcomeLabel::Figure(HomeFigure::Unread) => "unread messages",
        WelcomeLabel::Figure(HomeFigure::PersonalMentions) => "mentions of your name",
        WelcomeLabel::Figure(HomeFigure::DirectMessages) => "direct messages",
        WelcomeLabel::Figure(HomeFigure::EveryoneMentions) => "@tous mentions",
        WelcomeLabel::Figure(HomeFigure::ActiveServers) => "active servers",
        WelcomeLabel::Figure(HomeFigure::InVoice) => "people in voice",
        WelcomeLabel::SeeAllAndSort => "See all and organize",
        WelcomeLabel::Join => "Join",
        WelcomeLabel::AboutYou => "Talking about you",
        WelcomeLabel::Live => "Live",
        WelcomeLabel::JoinCall => "Join the call",
        WelcomeLabel::OpenServer => "Open server",
        WelcomeLabel::ElsewhereUpToDate => "Everything else is up to date",
        WelcomeLabel::SeeAllServers => "See all your servers",
    }
}

pub(crate) fn text(text: &WelcomeText) -> String {
    match text {
        WelcomeText::LastVisit(visit) => last_visit(visit),
        WelcomeText::Greeting(name) => format!("Welcome back, {name}."),
        WelcomeText::Calm(name) => format!("All quiet, {name}."),
        WelcomeText::Talking(0) => "No one is talking right now.".to_owned(),
        WelcomeText::Talking(1) => "One channel is talking right now.".to_owned(),
        WelcomeText::Talking(count) => format!("{count} channels are talking right now."),
        WelcomeText::CalmReading(0) => "All read.".to_owned(),
        WelcomeText::CalmReading(1) => "1 unread message, no mentions.".to_owned(),
        WelcomeText::CalmReading(count) => format!("{count} unread messages, no mentions."),
        WelcomeText::Online {
            online,
            members: None,
        } => format!("{online} online"),
        WelcomeText::Online {
            online,
            members: Some(1),
        } => format!("{online} online · 1 member"),
        WelcomeText::Online {
            online,
            members: Some(members),
        } => format!("{online} online · {members} members"),
        WelcomeText::Unread(count) => format!("{count} unread"),
        WelcomeText::RoomInVoice(room, count) => format!("{room} · {count} in voice"),
        WelcomeText::Place(server, room) => format!("{server} · #{room}"),
        WelcomeText::People(people) => names(people),
        WelcomeText::MoreMentions(1) => "See the other mention".to_owned(),
        WelcomeText::MoreMentions(count) => format!("See the {count} other mentions"),
    }
}

/// "Since your last visit · Tuesday, 9:40 PM".
fn last_visit(visit: &LastVisit) -> String {
    let day = match visit.day {
        VisitDay::Today => "today".to_owned(),
        VisitDay::Yesterday => "yesterday".to_owned(),
        VisitDay::Weekday(day) => weekday(day).to_owned(),
        VisitDay::Date(date) => date.format("%m/%d/%Y").to_string(),
    };
    let (hour, half) = match visit.hour {
        0 => (12, "AM"),
        hour @ 1..=11 => (hour, "AM"),
        12 => (12, "PM"),
        hour => (hour - 12, "PM"),
    };
    format!(
        "Since your last visit · {day}, {hour}:{:02} {half}",
        visit.minute
    )
}

fn weekday(day: Weekday) -> &'static str {
    match day {
        Weekday::Mon => "Monday",
        Weekday::Tue => "Tuesday",
        Weekday::Wed => "Wednesday",
        Weekday::Thu => "Thursday",
        Weekday::Fri => "Friday",
        Weekday::Sat => "Saturday",
        Weekday::Sun => "Sunday",
    }
}

/// "Rom, Shadow, Kita and 2 others", "Lou and Nico".
fn names(people: &People) -> String {
    let mut parts = people.named.clone();
    if people.others > 0 {
        parts.push(format!("{} others", people.others));
    }
    match parts.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

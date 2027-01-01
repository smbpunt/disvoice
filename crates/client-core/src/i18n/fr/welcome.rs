//! Accueil, en français.

use chrono::Weekday;

use crate::app::HomeFigure;
use crate::app::home::live::People;
use crate::app::home::visit::{LastVisit, VisitDay};
use crate::i18n::welcome::{WelcomeLabel, WelcomeText};

pub(crate) fn label(label: WelcomeLabel) -> &'static str {
    match label {
        WelcomeLabel::Welcome => "Bienvenue.",
        WelcomeLabel::WhatAwaits => "Voici ce qui vous attend.",
        WelcomeLabel::Figure(HomeFigure::Unread) => "messages non lus",
        WelcomeLabel::Figure(HomeFigure::PersonalMentions) => "mentions de votre nom",
        WelcomeLabel::Figure(HomeFigure::DirectMessages) => "messages privés",
        WelcomeLabel::Figure(HomeFigure::EveryoneMentions) => "mentions @tous",
        WelcomeLabel::Figure(HomeFigure::ActiveServers) => "serveurs actifs",
        WelcomeLabel::Figure(HomeFigure::InVoice) => "personnes en vocal",
        WelcomeLabel::SeeAllAndSort => "Tout voir et ranger",
        WelcomeLabel::Join => "Rejoindre",
        WelcomeLabel::AboutYou => "On parle de vous",
        WelcomeLabel::Live => "En direct",
        WelcomeLabel::JoinCall => "Rejoindre l'appel",
        WelcomeLabel::OpenServer => "Ouvrir le serveur",
        WelcomeLabel::ElsewhereUpToDate => "Ailleurs, tout est à jour",
        WelcomeLabel::SeeAllServers => "Voir tous vos serveurs",
    }
}

pub(crate) fn text(text: &WelcomeText) -> String {
    match text {
        WelcomeText::LastVisit(visit) => last_visit(visit),
        WelcomeText::Greeting(name) => format!("Bon retour, {name}."),
        WelcomeText::Calm(name) => format!("Tout est calme, {name}."),
        WelcomeText::Talking(0) => "Personne ne parle en ce moment.".to_owned(),
        WelcomeText::Talking(1) => "Un salon parle en ce moment.".to_owned(),
        WelcomeText::Talking(count) => format!("{count} salons parlent en ce moment."),
        WelcomeText::CalmReading(0) => "Tout est lu.".to_owned(),
        WelcomeText::CalmReading(1) => "1 message non lu, aucune mention.".to_owned(),
        WelcomeText::CalmReading(count) => format!("{count} messages non lus, aucune mention."),
        WelcomeText::Online {
            online,
            members: None,
        } => format!("{online} en ligne"),
        WelcomeText::Online {
            online,
            members: Some(1),
        } => format!("{online} en ligne · 1 membre"),
        WelcomeText::Online {
            online,
            members: Some(members),
        } => {
            format!("{online} en ligne · {members} membres")
        }
        WelcomeText::Unread(1) => "1 non lu".to_owned(),
        WelcomeText::Unread(count) => format!("{count} non lus"),
        WelcomeText::RoomInVoice(room, count) => format!("{room} · {count} en vocal"),
        WelcomeText::Place(server, room) => format!("{server} · #{room}"),
        WelcomeText::People(people) => names(people),
        WelcomeText::MoreMentions(1) => "Voir l'autre mention".to_owned(),
        WelcomeText::MoreMentions(count) => format!("Voir les {count} autres mentions"),
    }
}

/// « Depuis votre dernier passage · mardi, 21 h 40 ».
fn last_visit(visit: &LastVisit) -> String {
    let day = match visit.day {
        VisitDay::Today => "aujourd'hui".to_owned(),
        VisitDay::Yesterday => "hier".to_owned(),
        VisitDay::Weekday(day) => weekday(day).to_owned(),
        VisitDay::Date(date) => date.format("%d/%m/%Y").to_string(),
    };
    format!(
        "Depuis votre dernier passage · {day}, {} h {:02}",
        visit.hour, visit.minute
    )
}

fn weekday(day: Weekday) -> &'static str {
    match day {
        Weekday::Mon => "lundi",
        Weekday::Tue => "mardi",
        Weekday::Wed => "mercredi",
        Weekday::Thu => "jeudi",
        Weekday::Fri => "vendredi",
        Weekday::Sat => "samedi",
        Weekday::Sun => "dimanche",
    }
}

/// « Rom, Shadow, Kita et 2 autres », « Lou et Nico ».
fn names(people: &People) -> String {
    let mut parts = people.named.clone();
    if people.others > 0 {
        parts.push(format!("{} autres", people.others));
    }
    match parts.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} et {last}", rest.join(", ")),
    }
}

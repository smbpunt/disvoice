//! « Membres » de l'administration, en français.

use crate::app::ShownMembers;

use crate::i18n::admin_members::{Ago, MemberGroup, MembersLabel, MembersText};

pub(crate) fn label(label: MembersLabel) -> &'static str {
    match label {
        MembersLabel::Group(MemberGroup::Online) => "En ligne",
        MembersLabel::Group(MemberGroup::Offline) => "Hors ligne",
        MembersLabel::Group(MemberGroup::Banned) => "Bannis",
        MembersLabel::Search => "Chercher un membre",
        MembersLabel::ClearSearch => "Vider la recherche",
        MembersLabel::Loading => "Chargement…",
        MembersLabel::More => "Voir plus",
        MembersLabel::Retry => "Réessayer",
        MembersLabel::NoMatch => "Aucun membre ne correspond.",
        MembersLabel::NobodyOffline => "Aucun membre hors ligne.",
        MembersLabel::NoVisitorOffline => "Aucun visiteur hors ligne.",
        MembersLabel::Filter(ShownMembers::Everyone) => "Tous",
        MembersLabel::Filter(ShownMembers::Visitors) => "Visiteurs",
        MembersLabel::You => "(vous)",
        MembersLabel::AddRole => "Ajouter un rôle",
        MembersLabel::Ban => "Bannir",
        MembersLabel::LiftBan => "Lever le bannissement",
        MembersLabel::Forever => "Définitivement",
        MembersLabel::LastAdmin => "il faut au moins un admin",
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
        MembersText::TakeRole(role) => format!("Retirer le rôle « {role} »"),
        MembersText::Seen(ago) => seen(*ago),
        MembersText::Until(date) => format!("Jusqu'au {date}"),
        MembersText::Key(start) => format!("Clé {start}…"),
        MembersText::LoadFailed(reason) => format!("Liste des membres : {reason}"),
    }
}

fn seen(ago: Ago) -> String {
    let past = |count: i64, one: &str, many: &str| {
        format!("il y a {count} {}", if count == 1 { one } else { many })
    };
    match ago {
        Ago::Now => "à l'instant".to_owned(),
        Ago::Minutes(count) => past(count, "minute", "minutes"),
        Ago::Hours(count) => past(count, "heure", "heures"),
        Ago::Yesterday => "hier".to_owned(),
        Ago::Days(count) => past(count, "jour", "jours"),
        Ago::Weeks(count) => past(count, "semaine", "semaines"),
        Ago::Months(count) => past(count, "mois", "mois"),
        Ago::Years(count) => past(count, "an", "ans"),
    }
}

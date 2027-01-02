//! Plain-language text of the changes of the roles (F618), and of a channel
//! that more of them see.

use disvoice_protocol::{ChannelName, RoleColor, RoleName, ServerRight};

use super::super::diff::RoleChange;
use super::super::document::RoleSettings;
use super::super::plan::ServerFacts;
use crate::rights::OwnRights;

/// Sentence describing the change.
pub(super) fn sentence(change: &RoleChange, facts: &dyn ServerFacts) -> String {
    match change {
        RoleChange::Create { role, .. } => {
            let RoleSettings { parent, rights, .. } = &role.settings;
            let parts = [parent.as_ref().map(parent_text), Some(rights_text(*rights))];
            let parts: Vec<String> = parts.into_iter().flatten().collect();
            format!("crée le rôle « {} » : {}", role.name, parts.join(", "))
        }
        RoleChange::Rename { from, to, .. } => format!("renomme le rôle « {from} » en « {to} »"),
        RoleChange::Update { name, from, to, .. } => {
            format!("modifie le rôle « {name} » : {}", delta(from, to))
        }
        RoleChange::Move { name, position, .. } => {
            super::moved(&format!("le rôle « {name} »"), *position, "")
        }
        RoleChange::Delete { id, name } => match facts.role_holders(*id) {
            0 => format!("supprime le rôle « {name} », que personne n'a"),
            1 => format!("supprime le rôle « {name} », retiré à 1 membre"),
            count => format!("supprime le rôle « {name} », retiré à {count} membres"),
        },
    }
}

/// What changes in a role.
fn delta(from: &RoleSettings, to: &RoleSettings) -> String {
    let color = (from.color != to.color).then(|| format!("couleur {}", color_text(to.color)));
    let parent = to
        .parent
        .as_ref()
        .filter(|to| from.parent.as_ref() != Some(to));
    let rights = (from.rights != to.rights).then(|| rights_text(to.rights));
    let parts = [color, parent.map(parent_text), rights];
    parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

fn parent_text(parent: &RoleName) -> String {
    format!("a aussi les droits de « {parent} »")
}

/// « droits propres : gérer les canaux, modérer le vocal ».
fn rights_text(rights: OwnRights) -> String {
    let rights: Vec<&str> = rights.iter().map(right_text).collect();
    match rights.is_empty() {
        true => "aucun droit propre".to_owned(),
        false => format!("droits propres : {}", rights.join(", ")),
    }
}

fn right_text(right: ServerRight) -> &'static str {
    match right {
        ServerRight::ManageChannels => "gérer les canaux",
        ServerRight::ModerateMessages => "modérer les messages",
        ServerRight::ModerateVoice => "modérer le vocal",
        ServerRight::ManageMembers => "gérer les membres",
        ServerRight::GiveRoles => "donner des rôles",
        ServerRight::ManageGifs => "gérer les GIF",
        ServerRight::SeeMembers => "voir les membres et leur écrire",
    }
}

fn color_text(color: RoleColor) -> &'static str {
    match color {
        RoleColor::White => "blanche",
        RoleColor::Blue => "bleue",
        RoleColor::Green => "verte",
        RoleColor::Purple => "violette",
        RoleColor::Pink => "rose",
        RoleColor::Orange => "orange",
        RoleColor::Turquoise => "turquoise",
        RoleColor::Yellow => "jaune",
        RoleColor::Gray | RoleColor::Unknown => "grise",
    }
}

/// Most characters of the names of a list: both fit in a summary with the name
/// of the channel, and the lines of fifty channels in a message.
const MAX_NAMES_CHARS: usize = 100;

/// « ouvre #staff à plus de rôles (avant : Modo ; après : Membre, Modo) »: the
/// roles that see the channel.
pub(crate) fn exposure_text(
    channel: &ChannelName,
    before: &[RoleName],
    after: &[RoleName],
) -> String {
    format!(
        "ouvre #{channel} à plus de rôles (avant : {} ; après : {})",
        names_text(before),
        names_text(after)
    )
}

/// The channels that the plan shows to more roles and does not name.
pub(crate) fn more_exposures_text(count: usize) -> String {
    match count {
        1 => "ouvre aussi 1 autre canal à plus de rôles".to_owned(),
        _ => format!("ouvre aussi {count} autres canaux à plus de rôles"),
    }
}

/// « Membre, Modo +3 »; without any, the admins alone.
fn names_text(names: &[RoleName]) -> String {
    let mut text = String::new();
    for (index, name) in names.iter().enumerate() {
        let separator = if index == 0 { "" } else { ", " };
        let longer = format!("{text}{separator}{name}");
        if longer.chars().count() > MAX_NAMES_CHARS {
            return format!("{text} +{}", names.len() - index);
        }
        text = longer;
    }
    match names.is_empty() {
        true => "admins seulement".to_owned(),
        false => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_protocol::MAX_CHANGE_SUMMARY_CHARS;

    fn names(names: &[&str]) -> Vec<RoleName> {
        let names = names.iter().map(|name| RoleName::new(*name));
        names.map(Result::unwrap).collect()
    }

    /// F618: fifty roles with the longest names still make a sentence that the
    /// protocol carries, which says how many it leaves out.
    #[test]
    fn a_channel_open_to_fifty_roles_fits_in_a_summary() {
        let channel = ChannelName::new("c".repeat(64)).unwrap();
        let long: Vec<String> = (10..60).map(|n| format!("{n}{}", "é".repeat(30))).collect();
        let long: Vec<&str> = long.iter().map(String::as_str).collect();
        let text = exposure_text(&channel, &names(&long[..49]), &names(&long));
        assert!(text.chars().count() <= MAX_CHANGE_SUMMARY_CHARS, "{text}");
        assert!(text.contains(" +47)"), "{text}");
    }

    #[test]
    fn who_sees_the_channel_before_and_after_is_named() {
        let channel = ChannelName::new("staff").unwrap();
        assert_eq!(
            exposure_text(&channel, &[], &names(&["Membre", "Modo"])),
            "ouvre #staff à plus de rôles (avant : admins seulement ; après : Membre, Modo)"
        );
    }
}

//! Onglet « Rôles » de l'administration, en français.

use disvoice_protocol::ServerRight;

use crate::i18n::roles::{RolesLabel, RolesText};

pub(crate) fn label(label: RolesLabel) -> &'static str {
    match label {
        RolesLabel::Tab => "Rôles",
        RolesLabel::NameRule => "Le nom d'un rôle fait de 1 à 32 caractères, sur une ligne",
        RolesLabel::Color => "Couleur",
        RolesLabel::Parent => "A aussi les droits de",
        RolesLabel::AdminLine => "Peut tout",
        RolesLabel::VisitorLine => "Qui n'a aucun autre rôle",
        RolesLabel::EveryoneLine => "La base commune à tous",
        RolesLabel::Settings => "Réglages du rôle",
        RolesLabel::DeleteHint => "Supprimer le rôle",
        RolesLabel::NoRoleChosen => "Ouvrez les réglages d'un rôle depuis la liste.",
        RolesLabel::Rights => "Droits sur le serveur",
        RolesLabel::Right(right) => right_label(right),
        RolesLabel::AdminRights => "Ce rôle a tous les droits.",
        RolesLabel::Holders => "Qui a ce rôle",
        RolesLabel::Nobody => "Personne, hors membres bannis.",
        RolesLabel::Everybody => "Chacun a ce rôle.",
        RolesLabel::HoldersRead => "Lecture des membres hors ligne…",
        RolesLabel::HoldersFailed => "Les membres hors ligne n'ont pas pu être lus.",
        RolesLabel::NameTaken => "ce nom est déjà celui d'un autre rôle",
        RolesLabel::TooMany => "le serveur a déjà 50 rôles, le maximum",
        RolesLabel::Cycle => "le rôle choisi a déjà les droits de celui-ci",
    }
}

fn right_label(right: ServerRight) -> &'static str {
    match right {
        ServerRight::ManageChannels => "Gérer les canaux",
        ServerRight::ModerateMessages => "Modérer les messages",
        ServerRight::ModerateVoice => "Modérer le vocal",
        ServerRight::ManageMembers => "Gérer les membres",
        ServerRight::GiveRoles => "Donner des rôles",
        ServerRight::ManageGifs => "Gérer les GIF",
        ServerRight::SeeMembers => "Voir les membres et leur écrire",
    }
}

pub(crate) fn text(text: &RolesText) -> String {
    match text {
        RolesText::AlsoRightsOf(parent) => format!("A aussi les droits de : {parent}"),
        RolesText::From(parent) => format!("vient de {parent}"),
        RolesText::VisitorRights(everyone) => {
            format!("Aucun droit à lui : un visiteur a ceux de « {everyone} ».")
        }
    }
}

//! Fiche d'un membre, en français.

use disvoice_protocol::LinkSite;

use crate::state::Role;

use crate::i18n::member_card::{CardRemoval, MemberCardLabel, MemberCardText};

pub(crate) fn label(label: MemberCardLabel) -> &'static str {
    match label {
        MemberCardLabel::Offline => "Hors ligne",
        MemberCardLabel::Loading => "Chargement du profil…",
        MemberCardLabel::Close => "Fermer la fiche",
        MemberCardLabel::EditMine => "Modifier mon profil",
        MemberCardLabel::AdminTitle => "ADMINISTRATION",
        MemberCardLabel::Rename => "Changer le pseudo",
        MemberCardLabel::Photo => "Photo de profil",
        MemberCardLabel::KickHint => "Expulser du serveur ; la personne pourra revenir",
        MemberCardLabel::ClearTagline => "Supprimer l'accroche",
        MemberCardLabel::RemoveLink => "Retirer ce lien",
        MemberCardLabel::RemoveAvatar => "Retirer la photo",
        MemberCardLabel::OpenLinkQuestion => "Ouvrir ce lien dans votre navigateur ?",
        MemberCardLabel::Open => "Ouvrir",
        MemberCardLabel::Role(Role::Member) => "Membre",
        MemberCardLabel::Role(Role::Admin) => "Admin",
        MemberCardLabel::Site(site) => site_name(site),
        MemberCardLabel::DatePattern => "%d/%m/%Y",
    }
}

/// Nom d'un site, le même dans les deux langues.
pub(crate) fn site_name(site: LinkSite) -> &'static str {
    match site {
        LinkSite::Github => "GitHub",
        LinkSite::Gitlab => "GitLab",
        LinkSite::Twitch => "Twitch",
        LinkSite::Youtube => "YouTube",
        LinkSite::X => "X",
        LinkSite::Bluesky => "Bluesky",
        LinkSite::Instagram => "Instagram",
        LinkSite::Tiktok => "TikTok",
        LinkSite::Steam => "Steam",
        LinkSite::Reddit => "Reddit",
        LinkSite::Linkedin => "LinkedIn",
    }
}

pub(crate) fn text(text: &MemberCardText) -> String {
    match text {
        MemberCardText::MemberSince(date) => format!("Membre depuis le {date}"),
        MemberCardText::Messages(count @ (0 | 1)) => format!("{count} message"),
        MemberCardText::Messages(count) => format!("{count} messages"),
        MemberCardText::Unavailable(reason) => format!("Profil indisponible : {reason}"),
        MemberCardText::ConfirmBan { nickname, duration } => {
            format!("Bannir {nickname} ? Durée : {duration}.")
        }
        MemberCardText::Failed { removal, reason } => match removal {
            CardRemoval::Tagline => format!("Accroche non supprimée : {reason}"),
            CardRemoval::Link => format!("Lien non retiré : {reason}"),
            CardRemoval::Avatar => format!("Photo non retirée : {reason}"),
        },
    }
}

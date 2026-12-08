//! Serveurs, en français.

use disvoice_protocol::Role;

use crate::app::ServerMenuItem;
use crate::i18n::servers::{ServersLabel, ServersText};
use crate::i18n::{ConnectionText, ErrorText, Lang};

pub(crate) fn label(label: ServersLabel) -> &'static str {
    match label {
        ServersLabel::HostMissing => "Indiquez l'hôte du serveur",
        ServersLabel::HostInvalid => "Hôte invalide",
        ServersLabel::PortInvalid => "Port invalide (1 à 65535)",
        ServersLabel::NicknameInvalid => "Le pseudo doit faire de 2 à 32 caractères, sur une ligne",
        ServersLabel::PasswordInvalid => {
            "Mot de passe invalide (128 caractères au plus, sur une ligne)"
        }
        ServersLabel::PasswordMissing => "Indiquez le mot de passe du serveur",
        ServersLabel::AlreadyListed => "Ce serveur est déjà dans la liste",
        ServersLabel::CertificateRefused => "Certificat refusé : le serveur n'a pas été ajouté",
        ServersLabel::InviteIgnored => {
            "Lien d'invitation ignoré : terminez d'abord la fenêtre ou l'ajout en cours, \
             puis rouvrez le lien."
        }
        ServersLabel::InviteCopied => {
            "Lien d'invitation copié. Il ne contient ni mot de passe ni pseudo."
        }
        ServersLabel::Role(Role::Admin) => "admin",
        ServersLabel::Role(Role::Member) => "membre",
        ServersLabel::MenuItem(ServerMenuItem::CopyInvite) => "Copier le lien d'invitation",
        ServersLabel::MenuItem(ServerMenuItem::Administration) => "Administration",
        ServersLabel::MenuItem(ServerMenuItem::AdminToken) => "Jeton admin",
    }
}

pub(crate) fn text(text: &ServersText) -> String {
    match text {
        ServersText::InviteInvalid(error) => format!(
            "Lien d'invitation invalide : {}",
            ErrorText::Invite(*error).text(Lang::Fr)
        ),
        ServersText::ConnectFailed(cause) => format!(
            "Connexion impossible : {}",
            ConnectionText::Retry(*cause).text(Lang::Fr)
        ),
        ServersText::Unreachable(count) => format!("{count} serveur(s) injoignable(s)"),
        ServersText::InVoice(count) => format!("{count} en vocal"),
        ServersText::ConfirmRemoval(name) => format!(
            "Retirer « {name} » de la liste ? Vous pourrez l'ajouter de nouveau, avec le même \
             pseudo."
        ),
    }
}

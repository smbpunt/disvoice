//! Serveurs, en français.

use disvoice_protocol::Role;

use crate::app::ServerMenuItem;
use crate::i18n::servers::{DialogLabel, HomeLabel, ServersLabel, ServersText};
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
        ServersLabel::Home => "Accueil",
        ServersLabel::YourServers => "Vos serveurs",
        ServersLabel::AddServer => "Ajouter un serveur",
        ServersLabel::Retry => "Réessayer",
        ServersLabel::RemoveThisServer => "Retirer ce serveur",
        ServersLabel::ServerMenu => "Menu du serveur",
    }
}

pub(crate) fn home(label: HomeLabel) -> &'static str {
    match label {
        HomeLabel::NoServer => "Aucun serveur",
        HomeLabel::NoServerHint => "Ajoutez un serveur pour commencer.",
        HomeLabel::ToRead => "À lire",
        HomeLabel::AllRead => "Tout est lu",
        HomeLabel::ActiveServers => "Serveurs actifs",
        HomeLabel::UnreadMessages => "Messages non lus",
        HomeLabel::EveryoneMentions => "Mentions @tous",
        HomeLabel::PersonalMentions => "Mentions personnelles",
        HomeLabel::MostActive => "Serveurs les plus actifs",
    }
}

pub(crate) fn dialog(label: DialogLabel) -> &'static str {
    match label {
        DialogLabel::Connecting => "Connexion…",
        DialogLabel::Add => "Ajouter",
        DialogLabel::Host => "Hôte",
        DialogLabel::Port => "Port",
        DialogLabel::Nickname => "Pseudo",
        DialogLabel::OptionalPassword => "Mot de passe du serveur (si besoin)",
        DialogLabel::InviteServer => "Serveur du lien d'invitation",
        DialogLabel::InviteFingerprint => "Empreinte du lien d'invitation",
        DialogLabel::CertificateChanged => "Attention : le certificat du serveur a changé",
        DialogLabel::StoredFingerprint => "Empreinte mémorisée",
        DialogLabel::PresentedFingerprint => "Empreinte présentée",
        DialogLabel::Reject => "Refuser",
        DialogLabel::TrustCertificate => "Faire confiance au nouveau certificat",
        DialogLabel::InviteMismatch => "Attention : le lien d'invitation ne correspond pas",
        DialogLabel::LinkFingerprint => "Empreinte du lien",
        DialogLabel::KeepFingerprint => "Garder l'empreinte mémorisée",
        DialogLabel::PasswordTitle => "Mot de passe du serveur",
        DialogLabel::Password => "Mot de passe",
        DialogLabel::Later => "Plus tard",
        DialogLabel::SignIn => "Se connecter",
        DialogLabel::RemoveServerTitle => "Retirer le serveur",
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
        ServersText::CertificateChanged(address) => format!(
            "Le certificat présenté par {address} n'est pas celui mémorisé à la première \
             connexion. Le serveur a peut-être été réinstallé, ou quelqu'un se fait passer pour \
             lui. Vérifiez l'empreinte auprès de l'admin du serveur (elle est affichée dans ses \
             logs) avant de lui faire confiance."
        ),
        ServersText::InviteMismatch(address) => format!(
            "Le lien d'invitation pour {address} porte une autre empreinte que celle mémorisée \
             pour ce serveur. Le lien est peut-être ancien, ou falsifié. L'empreinte mémorisée \
             est gardée ; vérifiez auprès de l'admin du serveur."
        ),
    }
}

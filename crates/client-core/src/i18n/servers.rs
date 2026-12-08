//! Liste des serveurs, ajout d'un serveur, liens d'invitation et accueil
//! (F01, F05, F65, F70, F104 à F107, F153).

use disvoice_protocol::Role;

use super::{Lang, en, fr};
use crate::app::ServerMenuItem;
use crate::invite::InviteError;
use crate::servers::RetryCause;

/// Libellé court sur les serveurs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServersLabel {
    /// Hôte absent du formulaire d'ajout.
    HostMissing,
    /// Hôte refusé.
    HostInvalid,
    /// Port hors bornes.
    PortInvalid,
    /// Pseudo refusé.
    NicknameInvalid,
    /// Mot de passe du serveur refusé.
    PasswordInvalid,
    /// Mot de passe demandé mais vide (F02).
    PasswordMissing,
    /// Serveur déjà dans la liste.
    AlreadyListed,
    /// Empreinte refusée à l'ajout (F07).
    CertificateRefused,
    /// Lien ouvert pendant une fenêtre ou un ajout (F105).
    InviteIgnored,
    /// Lien d'invitation copié (F104).
    InviteCopied,
    /// Rôle en toutes lettres.
    Role(Role),
    /// Entrée du menu du serveur (F65).
    MenuItem(ServerMenuItem),
}

impl ServersLabel {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::servers::label(self),
            Lang::En => en::servers::label(self),
        }
    }
}

/// Phrase sur les serveurs, avec ses paramètres.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServersText {
    /// Lien d'invitation refusé, avec la raison (F105, F106).
    InviteInvalid(InviteError),
    /// Ajout impossible : le serveur ne répond pas comme il faut.
    ConnectFailed(RetryCause),
    /// Serveurs injoignables, sur l'accueil (F153).
    Unreachable(u64),
    /// Personnes en vocal sur un serveur, sur l'accueil.
    InVoice(usize),
    /// Question avant de retirer ce serveur (F70).
    ConfirmRemoval(String),
}

impl ServersText {
    /// Texte dans la langue demandée.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::servers::text(self),
            Lang::En => en::servers::text(self),
        }
    }
}

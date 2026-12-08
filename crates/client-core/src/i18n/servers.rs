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
    /// Accueil : onglet de la barre du haut et « ← Accueil » (F164, F165).
    Home,
    /// Onglet de la barre du haut et titre de la liste des serveurs (F164).
    YourServers,
    /// Bouton et fenêtre d'ajout d'un serveur (F01).
    AddServer,
    /// Reconnexion à un serveur hors ligne.
    Retry,
    /// Retrait d'un serveur hors ligne (F70).
    RemoveThisServer,
    /// Bulle du nom du serveur, qui ouvre son menu (F65).
    ServerMenu,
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

/// Libellé de l'accueil (F150, F151, F153) et de l'écran sans serveur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeLabel {
    /// Aucun serveur dans la liste : titre.
    NoServer,
    /// Aucun serveur dans la liste : marche à suivre.
    NoServerHint,
    /// Titre du récap de l'accueil (F151).
    ToRead,
    /// Rien à lire.
    AllRead,
    /// Chiffre : serveurs actifs.
    ActiveServers,
    /// Chiffre : messages non lus.
    UnreadMessages,
    /// Chiffre : mentions de tout le serveur.
    EveryoneMentions,
    /// Chiffre : mentions personnelles.
    PersonalMentions,
    /// Titre des cartes de l'accueil (F153).
    MostActive,
}

impl HomeLabel {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::servers::home(self),
            Lang::En => en::servers::home(self),
        }
    }
}

/// Libellé des fenêtres sur un serveur : ajout (F01), certificat changé
/// (F07), lien contredit (F107), mot de passe redemandé (F66), retrait
/// (F70).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogLabel {
    /// Ajout en cours.
    Connecting,
    /// Bouton d'ajout.
    Add,
    /// Champ de l'hôte.
    Host,
    /// Champ du port.
    Port,
    /// Champ du pseudo.
    Nickname,
    /// Champ du mot de passe, à l'ajout (F02).
    OptionalPassword,
    /// Serveur donné par un lien d'invitation (F105).
    InviteServer,
    /// Empreinte donnée par un lien d'invitation.
    InviteFingerprint,
    /// Titre de l'alerte d'empreinte (F07).
    CertificateChanged,
    /// Empreinte gardée à la première connexion.
    StoredFingerprint,
    /// Empreinte présentée par le serveur.
    PresentedFingerprint,
    /// Refus du nouveau certificat.
    Reject,
    /// Acceptation du nouveau certificat.
    TrustCertificate,
    /// Titre de l'alerte de lien contredit (F107).
    InviteMismatch,
    /// Empreinte du lien contredit.
    LinkFingerprint,
    /// Bouton qui garde l'empreinte connue.
    KeepFingerprint,
    /// Titre du mot de passe redemandé (F66).
    PasswordTitle,
    /// Champ du mot de passe redemandé.
    Password,
    /// Remet le mot de passe à plus tard.
    Later,
    /// Connexion avec le mot de passe saisi.
    SignIn,
    /// Titre de la confirmation du retrait (F70).
    RemoveServerTitle,
}

impl DialogLabel {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::servers::dialog(self),
            Lang::En => en::servers::dialog(self),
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
    /// Certificat changé pour cette adresse (F07).
    CertificateChanged(String),
    /// Lien d'invitation contredit pour cette adresse (F107).
    InviteMismatch(String),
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

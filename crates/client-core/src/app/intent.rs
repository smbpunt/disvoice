//! Actions de l'utilisateur, telles que l'interface les transmet au modèle.

use disvoice_protocol::{ChannelId, MAX_MESSAGE_CHARS, MAX_PASSWORD_CHARS, MessageId};

use crate::servers::ServerId;

/// Champ de saisie de l'application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    /// Ajout d'un serveur : hôte.
    Host,
    /// Ajout d'un serveur : port.
    Port,
    /// Ajout d'un serveur : pseudo.
    Nickname,
    /// Ajout d'un serveur : mot de passe du serveur, facultatif.
    Password,
    /// Mot de passe redemandé pour un serveur déjà ajouté.
    PromptPassword,
    /// Message en cours d'écriture ou de modification.
    Composer,
}

impl Field {
    /// Tous les champs.
    pub const ALL: [Field; 6] = [
        Field::Host,
        Field::Port,
        Field::Nickname,
        Field::Password,
        Field::PromptPassword,
        Field::Composer,
    ];

    /// Nombre maximal de caractères saisissables.
    pub fn max_chars(self) -> Option<usize> {
        match self {
            Field::Port => Some(5),
            Field::Password | Field::PromptPassword => Some(MAX_PASSWORD_CHARS),
            Field::Composer => Some(MAX_MESSAGE_CHARS),
            Field::Host | Field::Nickname => None,
        }
    }

    /// Le texte est-il masqué à l'écran (mot de passe) ?
    pub fn masked(self) -> bool {
        match self {
            Field::Password | Field::PromptPassword => true,
            Field::Host | Field::Port | Field::Nickname | Field::Composer => false,
        }
    }
}

/// Action de l'utilisateur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    /// Le texte d'un champ a changé.
    Edit(Field, String),
    /// Entrée dans un champ : valide le formulaire ou envoie le message.
    Submit(Field),
    /// Échap : ferme la fenêtre de saisie ouverte ou annule la modification
    /// d'un message. L'alerte d'empreinte exige un choix explicite.
    Cancel,
    /// Ouvre le formulaire d'ajout d'un serveur (F01).
    OpenAddServer,
    /// Valide le formulaire d'ajout d'un serveur.
    ConfirmAddServer,
    /// Valide le mot de passe redemandé.
    ConfirmPassword,
    /// Affiche un serveur de la barre latérale (F05, F06).
    SelectServer(ServerId),
    /// Relance la connexion arrêtée d'un serveur.
    Reconnect(ServerId),
    /// Retire un serveur de la liste.
    RemoveServer(ServerId),
    /// Ouvre le chat d'un canal, texte ou vocal (F06, F11).
    SelectChannel(ChannelId),
    /// Charge la page d'historique précédente (F32).
    LoadOlder,
    /// Envoie le message en cours, ou la modification en cours (F30, F33).
    SendDraft,
    /// Modifie un de ses messages (F33).
    StartEdit(MessageId),
    /// Supprime un message : le sien, ou n'importe lequel pour un admin
    /// (F33, F34).
    DeleteMessage(MessageId),
    /// Alerte d'empreinte : faire confiance au nouveau certificat.
    TrustCertificate,
    /// Alerte d'empreinte : refuser le nouveau certificat.
    RejectCertificate,
    /// Ferme le bandeau d'information.
    DismissNotice,
}

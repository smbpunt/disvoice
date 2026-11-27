//! Effets demandés par le modèle, exécutés par le moteur de l'application
//! (gestionnaire de serveurs, fichiers).

use disvoice_protocol::{ChannelId, ClientMessage, MessageBody, MessageId, ServerPassword};

use crate::connection::ConnectRequest;
use crate::fingerprint::Fingerprint;
use crate::server_list::ServerList;
use crate::servers::ServerId;

/// D'où vient une connexion à ouvrir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    /// Serveur de la liste enregistrée, au lancement.
    Saved,
    /// Formulaire d'ajout.
    Form,
}

/// Raison d'une requête, pour expliquer son éventuel échec.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Purpose {
    /// Envoi d'un message ; le texte est rendu au brouillon en cas d'échec.
    Send(MessageBody),
    /// Modification d'un message.
    Edit,
    /// Suppression d'un message.
    Delete,
    /// Page d'historique d'un canal.
    History(ChannelId),
}

/// Effet à exécuter.
#[derive(Debug, Clone)]
pub(crate) enum Command {
    /// Ajouter un serveur au gestionnaire et s'y connecter.
    Connect {
        request: ConnectRequest,
        origin: Origin,
    },
    /// Envoyer une requête au serveur.
    Request {
        server: ServerId,
        message: ClientMessage,
        purpose: Purpose,
    },
    /// Marquer un canal lu jusqu'à ce message (F35).
    MarkRead {
        server: ServerId,
        channel: ChannelId,
        message: MessageId,
    },
    /// Relancer une connexion arrêtée.
    Reconnect(ServerId),
    /// Relancer une connexion avec un autre mot de passe.
    ReconnectWithPassword {
        server: ServerId,
        password: ServerPassword,
    },
    /// Accepter le nouveau certificat d'un serveur.
    TrustCertificate {
        server: ServerId,
        presented: Fingerprint,
    },
    /// Se déconnecter d'un serveur et l'oublier.
    Remove(ServerId),
    /// Enregistrer la liste des serveurs (F05).
    SaveServers(ServerList),
}

//! Effets demandés par le modèle, exécutés par le moteur de l'application
//! (gestionnaire de serveurs, fichiers).

use std::path::PathBuf;

use disvoice_protocol::{ChannelId, ClientMessage, MessageBody, MessageId, ServerPassword};

use super::audio_prefs::AudioPrefs;

use crate::audio::{CueKind, MicTestAction};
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
    /// Début ou fin de parole (F25) : un échec est sans conséquence.
    Speaking,
    /// Action d'administration, décrite en quelques mots.
    Admin(&'static str),
    /// Jeton admin du premier démarrage (F42).
    Token,
}

/// Effet à exécuter.
#[derive(Debug, Clone)]
pub(crate) enum Command {
    /// Ajouter un serveur au gestionnaire et s'y connecter.
    Connect {
        request: ConnectRequest,
        origin: Origin,
        /// Empreinte d'un lien d'invitation, à épingler (F107).
        pin: Option<Fingerprint>,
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
    /// Rejoindre un canal vocal ; l'éventuel canal actif d'un autre serveur
    /// est quitté (F07).
    JoinVoice {
        server: ServerId,
        channel: ChannelId,
    },
    /// Quitter le canal vocal actif.
    LeaveVoice,
    /// Jouer un son d'interface, localement (F58).
    Cue(CueKind),
    /// Enregistrer les réglages audio.
    SaveAudio(Box<AudioPrefs>),
    /// Énumérer les périphériques audio (F22).
    ListDevices,
    /// Commencer ou arrêter le test du micro (F127).
    MicTest(MicTestAction),
    /// Exporter l'identité vers ce fichier (F03).
    ExportIdentity(PathBuf),
    /// Importer l'identité de ce fichier, qui remplace l'actuelle (F03).
    ImportIdentity(PathBuf),
}

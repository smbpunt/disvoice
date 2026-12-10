//! Effets demandés par le modèle, exécutés par le moteur de l'application
//! (gestionnaire de serveurs, fichiers).

use std::path::PathBuf;

use disvoice_protocol::{
    ChannelId, ClientMessage, HistoryAnchor, MessageBody, MessageId, PinState, ServerPassword,
    UserId,
};

use super::audio_prefs::AudioPrefs;
use super::composer::SentReply;
use super::debug_export::ExportRequest;
use super::interface_prefs::InterfacePrefs;
use super::library::Library;

use crate::audio::{CueKind, MicTestAction};
use crate::connection::ConnectRequest;
use crate::fingerprint::Fingerprint;
use crate::i18n::AdminAction;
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
    /// Envoi d'une réponse (F211) ; le texte est rendu au brouillon en cas
    /// d'échec, avec la bande sauf si le message visé n'existe plus.
    Reply(SentReply),
    /// Modification d'un message.
    Edit,
    /// Suppression d'un message.
    Delete,
    /// Page d'historique d'un canal.
    History(ChannelId),
    /// Page autour d'un message, pour y sauter (F214).
    Jump(ChannelId, MessageId),
    /// Début ou fin de parole (F25) : un échec est sans conséquence.
    Speaking,
    /// Action d'administration, nommée dans l'explication d'un refus.
    Admin(AdminAction),
    /// Jeton admin du premier démarrage (F42).
    Token,
    /// Partage d'écran (F117–F124) : la réponse compte, `ack` compris.
    Share(ShareRequest),
    /// Réaction ajoutée, retirée ou effacée (F207, F210) : un refus de la
    /// limite à 5 emojis dit le texte de F209.
    React,
    /// Qui a réagi à cet emoji de ce message (F208) : un échec est dit
    /// dans l'infobulle.
    Reactors(MessageId, disvoice_protocol::Emoji),
    /// Épingler (`Pinned`) ou désépingler (`Unpinned`) un message (F217).
    Pin(PinState),
    /// Page de la liste des épinglés d'un canal (F218) : `None` pour les
    /// plus récents, sinon ceux d'avant ce message.
    Pins(ChannelId, Option<MessageId>),
    /// Page de résultats de recherche (F222), par son numéro de demande.
    Search(u64),
}

impl Purpose {
    /// Le modèle attend-il aussi l'`ack` de cette requête ?
    pub(crate) fn wants_ack(&self) -> bool {
        matches!(
            self,
            Self::Share(ShareRequest::Start | ShareRequest::Watch(_))
        )
    }

    /// Raison d'une demande de page d'historique : un saut pour `around`.
    pub(crate) fn of_history(channel: ChannelId, anchor: HistoryAnchor) -> Self {
        match anchor {
            HistoryAnchor::Around { message_id } => Self::Jump(channel, message_id),
            HistoryAnchor::Latest | HistoryAnchor::Before { .. } | HistoryAnchor::After { .. } => {
                Self::History(channel)
            }
        }
    }
}

/// Requête du partage d'écran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShareRequest {
    /// `start_share` : annonce du partage.
    Start,
    /// `stop_share` de son propre partage.
    Stop,
    /// `stop_share` du partage d'un autre, par un admin (F124).
    StopOther,
    /// `watch_share` vers ce partageur.
    Watch(UserId),
    /// `unwatch_share`.
    Unwatch,
}

/// Effet du partage d'écran, exécuté par la chaîne de partage du moteur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShareCommand {
    /// Lister les sources du sélecteur dessiné par le client.
    ListSources,
    /// Ouvrir la source `choice` de la liste, ou le sélecteur du système,
    /// et démarrer sa capture à cette qualité.
    Open {
        choice: Option<crate::media::SourceKey>,
        quality: crate::media::ShareQuality,
    },
    /// Lâcher la source ouverte, jamais annoncée.
    Discard,
    /// Relier la capture à la session `screen` de ce serveur (après l'`ack`
    /// de `start_share`).
    Begin(ServerId),
    /// Arrêter la capture et l'encodage du partage émis.
    StopSending,
    /// Ne plus rien montrer et demander à regarder ce partage
    /// (`watch_share`).
    RequestWatch { server: ServerId, sharer: UserId },
    /// Décoder et montrer ce partage (après l'`ack` de `watch_share`).
    View { server: ServerId, sharer: UserId },
    /// Ne plus décoder ni montrer de partage.
    Unwatch,
    /// Fermer la session `screen` : vocal quitté ou perdu.
    Close,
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
    /// Demander une page d'historique placée par `anchor` (F32, F214) :
    /// la fenêtre du canal ne prend plus que celle-là.
    FetchHistory {
        server: ServerId,
        channel: ChannelId,
        anchor: HistoryAnchor,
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
    /// Enregistrer les réglages d'interface (F161, F186).
    SaveInterface(InterfacePrefs),
    /// Énumérer les périphériques audio (F22).
    ListDevices,
    /// Commencer ou arrêter le test du micro (F127).
    MicTest(MicTestAction),
    /// Exporter l'identité vers ce fichier (F03).
    ExportIdentity(PathBuf),
    /// Importer l'identité de ce fichier, qui remplace l'actuelle (F03).
    ImportIdentity(PathBuf),
    /// Partage d'écran (F117–F124).
    Share(ShareCommand),
    /// Écrire l'archive de débogage dans le dossier choisi (F148).
    ExportLogs(Box<ExportRequest>),
    /// Enregistrer les réglages d'interface pour la seule date de la
    /// dernière visite (F167) : un échec n'est que journalisé.
    SaveVisit(InterfacePrefs),
    /// Enregistrer le rangement de « Vos serveurs », dans le dossier du
    /// client seulement (F179).
    SaveLibrary(Box<Library>),
}

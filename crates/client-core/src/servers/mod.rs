//! Gestionnaire multi-serveurs (F06–F08) : une connexion par serveur
//! ajouté, chacune avec son [`ServerState`], un flux d'événements étiquetés
//! par serveur, un seul canal vocal actif tous serveurs confondus, et la
//! reconnexion automatique avec retour dans le dernier canal vocal.
//!
//! Chaque connexion vit dans sa propre tâche et parle au gestionnaire par
//! messages. Le gestionnaire applique les événements à l'état de chaque
//! serveur quand l'application les lit avec [`ServerManager::next_event`] :
//! il faut donc la lire en continu.
//!
//! Les trames vocales passent par [`VoiceIo`], indépendamment du serveur :
//! la chaîne audio s'y branche une fois pour toutes.

mod backoff;
mod events;
mod link;
mod options;
mod passwords;
mod policy;
mod recovery;
mod reserved;
#[cfg(feature = "share")]
mod screen;
mod voice_target;

use std::collections::BTreeMap;
use std::sync::Arc;

use disvoice_protocol::{ChannelId, ClientMessage, MessageId, SelfVoice};
use tokio::sync::{broadcast, mpsc, oneshot, watch};

use crate::address::ServerAddress;
use crate::connection::ConnectRequest;
use crate::fingerprint::Fingerprint;
use crate::identity::Identity;
use crate::known_servers::KnownServers;
use crate::passwords::PasswordEvent;
use crate::state::ServerState;
pub use backoff::{Jitter, ReconnectPolicy, SystemJitter};
pub use events::{
    PendingRequest, RequestError, ServerEvent, ServerEventKind, ServerFrame, ServerId, VoiceIo,
    VoiceSender, VoiceStatus,
};
pub use link::Keepalive;
use link::{LinkCommand, LinkEvent, LinkHandle, LinkShared};
pub use options::ManagerOptions;
pub use policy::{ConnectionStatus, RetryCause, StopReason, UnusableAddress};
use reserved::is_reserved;
use voice_target::VoiceTarget;

/// Trames vocales reçues en attente de lecture (une seconde de cinq locuteurs).
const INCOMING_FRAMES: usize = 256;

/// Trames à émettre en attente, par serveur.
const OUTGOING_FRAMES: usize = 64;

/// Le serveur est déjà ajouté.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("serveur déjà ajouté ({0})")]
pub struct AlreadyAdded(pub ServerId);

/// Serveur ajouté et ce qu'on en sait.
struct Entry {
    address: ServerAddress,
    /// Ce qu'a saisi l'utilisateur, mot de passe (saisi ou gardé) compris :
    /// de quoi relancer la connexion (nouveau mot de passe, nouveau
    /// certificat accepté).
    request: ConnectRequest,
    /// Empreinte d'un lien d'invitation, épinglée tant que le serveur n'a
    /// pas d'empreinte enregistrée (F107).
    invite_pin: Option<Fingerprint>,
    link: LinkHandle,
    status: ConnectionStatus,
    state: Option<ServerState>,
    /// Adresse locale de la dernière connexion établie (session `screen`).
    #[cfg(feature = "share")]
    local_ip: Option<std::net::IpAddr>,
}

/// Connexions à plusieurs serveurs à la fois (F06).
pub struct ServerManager {
    shared: LinkShared,
    known: KnownServers,
    /// Mots de passe gardés (F130) ; `None` : aucun n'est gardé.
    passwords: Option<passwords::PasswordStore>,
    servers: BTreeMap<ServerId, Entry>,
    events: mpsc::UnboundedReceiver<(ServerId, LinkEvent)>,
    voice: VoiceTarget,
    active: watch::Sender<Option<ServerId>>,
    self_voice: watch::Sender<SelfVoice>,
    next_id: u32,
}

impl ServerManager {
    /// Gestionnaire vide ; rend aussi les canaux des trames vocales. Les
    /// certificats sont épinglés dans `known` (enregistré à chaque nouvel
    /// épinglage).
    pub fn new(
        identity: Arc<Identity>,
        known: KnownServers,
        options: ManagerOptions,
    ) -> (Self, VoiceIo) {
        let (events_tx, events) = mpsc::unbounded_channel();
        let (frames_in, incoming) = mpsc::channel(INCOMING_FRAMES);
        let (frames_out, _) = broadcast::channel(OUTGOING_FRAMES);
        let (active, active_rx) = watch::channel(None);
        let (self_voice, self_voice_rx) = watch::channel(SelfVoice::Open);
        let shared = LinkShared {
            identity,
            reconnect: options.reconnect,
            keepalive: options.keepalive,
            jitter: options.jitter,
            events: events_tx,
            frames_in,
            frames_out: frames_out.clone(),
            active: active_rx,
            self_voice: self_voice_rx,
        };
        let manager = Self {
            shared,
            known,
            passwords: None,
            servers: BTreeMap::new(),
            events,
            voice: VoiceTarget::default(),
            active,
            self_voice,
            next_id: 1,
        };
        let io = VoiceIo {
            outgoing: VoiceSender::new(frames_out),
            incoming,
        };
        (manager, io)
    }

    /// Ajoute un serveur et commence à s'y connecter (F01). Sans mot de
    /// passe saisi, celui gardé est envoyé (F130) ; il reste en mémoire pour
    /// les reconnexions.
    pub fn add_server(&mut self, request: ConnectRequest) -> Result<ServerId, AlreadyAdded> {
        self.add_server_pinned(request, None)
    }

    /// Comme [`Self::add_server`], avec l'empreinte d'un lien d'invitation
    /// (F107) : épinglée dès la première connexion, sans alerte, un autre
    /// certificat arrêtant la connexion. Une empreinte déjà enregistrée
    /// pour cette adresse passe avant : jamais remplacée en silence.
    pub fn add_server_pinned(
        &mut self,
        mut request: ConnectRequest,
        invite_pin: Option<Fingerprint>,
    ) -> Result<ServerId, AlreadyAdded> {
        if let Some(id) = self.find(&request.address) {
            return Err(AlreadyAdded(id));
        }
        if request.password.is_none() {
            request.password = self.kept_password(&request.address);
        }
        let id = ServerId(self.next_id);
        self.next_id += 1;
        let address = request.address.clone();
        let pinned = self.known.pinned(&address).or(invite_pin);
        let link = link::spawn(id, request.clone(), pinned, self.shared.clone());
        let entry = Entry {
            address,
            request,
            invite_pin,
            link,
            status: ConnectionStatus::Connecting,
            state: None,
            #[cfg(feature = "share")]
            local_ip: None,
        };
        self.servers.insert(id, entry);
        Ok(id)
    }

    /// Se déconnecte d'un serveur et l'oublie, mot de passe gardé compris
    /// (F132) ; `false` s'il était inconnu.
    pub async fn remove_server(&mut self, id: ServerId) -> bool {
        let Some(entry) = self.servers.remove(&id) else {
            return false;
        };
        entry.link.stop().await;
        if let Some(store) = self.passwords.as_mut() {
            store.apply(&entry.address, PasswordEvent::Removed);
        }
        self.voice.lost(id);
        self.publish_active();
        true
    }

    /// Serveur ajouté à cette adresse.
    pub fn find(&self, address: &ServerAddress) -> Option<ServerId> {
        self.servers
            .iter()
            .find(|(_, entry)| entry.address == *address)
            .map(|(id, _)| *id)
    }

    /// Empreinte enregistrée pour cette adresse (F104, F107).
    pub fn pinned(&self, address: &ServerAddress) -> Option<Fingerprint> {
        self.known.pinned(address)
    }

    /// Serveurs ajoutés, dans l'ordre d'ajout.
    pub fn servers(&self) -> impl Iterator<Item = (ServerId, &ServerAddress)> {
        self.servers.iter().map(|(id, entry)| (*id, &entry.address))
    }

    /// État de la connexion à un serveur.
    pub fn status(&self, id: ServerId) -> Option<&ConnectionStatus> {
        self.servers.get(&id).map(|entry| &entry.status)
    }

    /// État du serveur, une fois connecté (gardé pendant une reconnexion).
    pub fn state(&self, id: ServerId) -> Option<&ServerState> {
        self.servers.get(&id)?.state.as_ref()
    }

    /// Canal vocal actif, tous serveurs confondus (F07).
    pub fn active_voice(&self) -> Option<(ServerId, ChannelId)> {
        self.voice.current()
    }

    /// Rejoint un canal vocal ; le canal actif d'un autre serveur est
    /// quitté d'abord (F07). Sur un serveur en reconnexion, le canal est
    /// rejoint dès le retour de la connexion.
    pub fn join_voice(&mut self, id: ServerId, channel: ChannelId) -> Result<(), RequestError> {
        let entry = self.servers.get(&id).ok_or(RequestError::UnknownServer)?;
        if matches!(entry.status, ConnectionStatus::Stopped(_)) {
            return Err(RequestError::NotConnected);
        }
        if let Some(previous) = self.voice.join(id, channel)
            && let Some(entry) = self.servers.get(&previous)
        {
            entry.link.send(LinkCommand::LeaveVoice);
        }
        // Dès maintenant, seul le nouveau serveur émet et rend des trames.
        self.publish_active();
        if !entry.link.send(LinkCommand::JoinVoice(channel)) {
            self.voice.lost(id);
            self.publish_active();
            return Err(RequestError::NotConnected);
        }
        Ok(())
    }

    /// Quitte le canal vocal actif, s'il y en a un.
    pub fn leave_voice(&mut self) {
        if let Some(server) = self.voice.leave()
            && let Some(entry) = self.servers.get(&server)
        {
            entry.link.send(LinkCommand::LeaveVoice);
        }
        self.publish_active();
    }

    /// Envoie une requête à un serveur (chat, canaux, administration…) et
    /// attend son `ack`. L'authentification et la signalisation vocale sont
    /// réservées au gestionnaire (`Reserved`).
    pub async fn request(&self, id: ServerId, message: ClientMessage) -> Result<(), RequestError> {
        self.submit(id, message)?.await
    }

    /// Envoie une requête sans en attendre la réponse : la réponse se lit
    /// sur le [`PendingRequest`] rendu, pendant que le gestionnaire
    /// continue de lire les événements.
    pub fn submit(
        &self,
        id: ServerId,
        message: ClientMessage,
    ) -> Result<PendingRequest, RequestError> {
        if is_reserved(&message) {
            return Err(RequestError::Reserved);
        }
        let entry = self.servers.get(&id).ok_or(RequestError::UnknownServer)?;
        let (reply, response) = oneshot::channel();
        if !entry.link.send(LinkCommand::Request { message, reply }) {
            return Err(RequestError::NotConnected);
        }
        Ok(PendingRequest(response))
    }

    /// Marque un canal lu jusqu'à ce message (F35) : tout de suite dans
    /// l'état local, puis auprès du serveur.
    pub fn mark_read(
        &mut self,
        id: ServerId,
        channel_id: ChannelId,
        message_id: MessageId,
    ) -> Result<PendingRequest, RequestError> {
        let state = self
            .servers
            .get_mut(&id)
            .ok_or(RequestError::UnknownServer)?
            .state
            .as_mut()
            .ok_or(RequestError::NotConnected)?;
        state.mark_read(channel_id, message_id);
        self.submit(
            id,
            ClientMessage::MarkRead {
                channel_id,
                message_id,
            },
        )
    }

    /// Prochain événement d'un des serveurs, après l'avoir appliqué à son
    /// état ; `None` ne se produit pas tant que le gestionnaire existe.
    pub async fn next_event(&mut self) -> Option<ServerEvent> {
        loop {
            let (server, event) = self.events.recv().await?;
            if let Some(kind) = self.apply(server, event).await {
                return Some(ServerEvent { server, kind });
            }
        }
    }

    /// Ferme toutes les connexions, et attend l'écriture des mots de passe
    /// gardés.
    pub async fn shutdown(mut self) {
        for (_, entry) in std::mem::take(&mut self.servers) {
            entry.link.stop().await;
        }
        if let Some(store) = self.passwords.take() {
            store.close().await;
        }
    }

    /// Applique un événement de connexion ; `None` pour un serveur retiré
    /// ou un événement sans intérêt pour l'application.
    async fn apply(&mut self, server: ServerId, event: LinkEvent) -> Option<ServerEventKind> {
        self.track_password(server, &event);
        let entry = self.servers.get_mut(&server)?;
        let kind = match event {
            LinkEvent::Status(status) => {
                entry.status = status.clone();
                if matches!(status, ConnectionStatus::Stopped(_)) {
                    self.voice.lost(server);
                    self.publish_active();
                }
                ServerEventKind::Status(status)
            }
            LinkEvent::Welcome {
                welcome,
                fingerprint,
                #[cfg(feature = "share")]
                local_ip,
            } => {
                entry.state = Some(ServerState::from_welcome(&welcome));
                #[cfg(feature = "share")]
                {
                    entry.local_ip = local_ip;
                }
                let address = entry.address.clone();
                self.pin(&address, fingerprint).await;
                ServerEventKind::Synchronized
            }
            LinkEvent::Message(message) => {
                if let Some(state) = entry.state.as_mut() {
                    state.apply(&message);
                }
                ServerEventKind::Message(message)
            }
            LinkEvent::Voice(status) => {
                self.voice_changed(server, &status);
                ServerEventKind::Voice(status)
            }
            LinkEvent::PasswordSet(_) => return None,
        };
        Some(kind)
    }

    /// Suit le canal vocal actif d'après la session vocale d'un serveur.
    fn voice_changed(&mut self, server: ServerId, status: &VoiceStatus) {
        match status {
            VoiceStatus::Left | VoiceStatus::Refused(..) => {
                self.voice.lost(server);
                self.publish_active();
            }
            // Le canal visé suit la session (déplacement par un admin).
            VoiceStatus::Joining(channel) | VoiceStatus::Connected(channel) => {
                self.voice.moved(server, *channel);
            }
            VoiceStatus::Interrupted(_) | VoiceStatus::Unreachable(_) => {}
        }
    }

    /// Annonce aux connexions quel serveur porte le canal vocal actif.
    fn publish_active(&self) {
        let server = self.voice.server();
        self.active.send_if_modified(|active| {
            let changed = *active != server;
            *active = server;
            changed
        });
    }
}

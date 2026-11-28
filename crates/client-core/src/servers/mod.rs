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
mod policy;
mod recovery;
mod voice_target;

use std::collections::BTreeMap;
use std::sync::Arc;

use disvoice_protocol::{ChannelId, ClientMessage, MessageId};
use tokio::sync::{broadcast, mpsc, oneshot, watch};

use crate::address::ServerAddress;
use crate::connection::ConnectRequest;
use crate::fingerprint::Fingerprint;
use crate::identity::Identity;
use crate::known_servers::KnownServers;
use crate::state::ServerState;
pub use backoff::{Jitter, ReconnectPolicy, SystemJitter};
pub use events::{
    PendingRequest, RequestError, ServerEvent, ServerEventKind, ServerFrame, ServerId, VoiceIo,
    VoiceSender, VoiceStatus,
};
pub use link::Keepalive;
use link::{LinkCommand, LinkEvent, LinkHandle, LinkShared};
pub use policy::{ConnectionStatus, RetryCause, StopReason};
use voice_target::VoiceTarget;

/// Trames vocales reçues en attente de lecture (une seconde de cinq locuteurs).
const INCOMING_FRAMES: usize = 256;

/// Trames à émettre en attente, par serveur.
const OUTGOING_FRAMES: usize = 64;

/// Réglages du gestionnaire.
#[derive(Clone)]
pub struct ManagerOptions {
    /// Attente entre deux tentatives de reconnexion.
    pub reconnect: ReconnectPolicy,
    /// Détection d'une connexion devenue muette.
    pub keepalive: Keepalive,
    /// Gigue des attentes.
    pub jitter: Arc<dyn Jitter>,
}

impl Default for ManagerOptions {
    fn default() -> Self {
        Self {
            reconnect: ReconnectPolicy::default(),
            keepalive: Keepalive::default(),
            jitter: Arc::new(SystemJitter),
        }
    }
}

/// Le serveur est déjà ajouté.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("serveur déjà ajouté ({0})")]
pub struct AlreadyAdded(pub ServerId);

/// Serveur ajouté et ce qu'on en sait.
struct Entry {
    address: ServerAddress,
    /// Ce qu'a saisi l'utilisateur, mot de passe compris : de quoi relancer
    /// la connexion (nouveau mot de passe, nouveau certificat accepté).
    request: ConnectRequest,
    link: LinkHandle,
    status: ConnectionStatus,
    state: Option<ServerState>,
}

/// Connexions à plusieurs serveurs à la fois (F06).
pub struct ServerManager {
    shared: LinkShared,
    known: KnownServers,
    servers: BTreeMap<ServerId, Entry>,
    events: mpsc::UnboundedReceiver<(ServerId, LinkEvent)>,
    voice: VoiceTarget,
    active: watch::Sender<Option<ServerId>>,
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
        let shared = LinkShared {
            identity,
            reconnect: options.reconnect,
            keepalive: options.keepalive,
            jitter: options.jitter,
            events: events_tx,
            frames_in,
            frames_out: frames_out.clone(),
            active: active_rx,
        };
        let manager = Self {
            shared,
            known,
            servers: BTreeMap::new(),
            events,
            voice: VoiceTarget::default(),
            active,
            next_id: 1,
        };
        let io = VoiceIo {
            outgoing: VoiceSender::new(frames_out),
            incoming,
        };
        (manager, io)
    }

    /// Ajoute un serveur et commence à s'y connecter (F01). Le mot de passe
    /// éventuel reste en mémoire pour les reconnexions.
    pub fn add_server(&mut self, request: ConnectRequest) -> Result<ServerId, AlreadyAdded> {
        if let Some(id) = self.find(&request.address) {
            return Err(AlreadyAdded(id));
        }
        let id = ServerId(self.next_id);
        self.next_id += 1;
        let address = request.address.clone();
        let pinned = self.known.pinned(&address);
        let link = link::spawn(id, request.clone(), pinned, self.shared.clone());
        let entry = Entry {
            address,
            request,
            link,
            status: ConnectionStatus::Connecting,
            state: None,
        };
        self.servers.insert(id, entry);
        Ok(id)
    }

    /// Se déconnecte d'un serveur et l'oublie ; `false` s'il était inconnu.
    pub async fn remove_server(&mut self, id: ServerId) -> bool {
        let Some(entry) = self.servers.remove(&id) else {
            return false;
        };
        entry.link.stop().await;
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

    /// Ferme toutes les connexions.
    pub async fn shutdown(mut self) {
        for (_, entry) in std::mem::take(&mut self.servers) {
            entry.link.stop().await;
        }
    }

    /// Applique un événement de connexion ; `None` pour un serveur retiré.
    async fn apply(&mut self, server: ServerId, event: LinkEvent) -> Option<ServerEventKind> {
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
            } => {
                entry.state = Some(ServerState::from_welcome(&welcome));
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
                if matches!(status, VoiceStatus::Left | VoiceStatus::Refused(..)) {
                    self.voice.lost(server);
                    self.publish_active();
                }
                ServerEventKind::Voice(status)
            }
        };
        Some(kind)
    }

    /// Épingle le certificat d'un serveur à sa première connexion.
    async fn pin(&mut self, address: &ServerAddress, fingerprint: Fingerprint) {
        if self.known.pinned(address).is_some() {
            return;
        }
        self.known.trust(address, fingerprint);
        self.save_known(address).await;
    }

    /// Enregistre les empreintes épinglées, hors de la tâche asynchrone.
    async fn save_known(&self, address: &ServerAddress) {
        let snapshot = self.known.clone();
        match tokio::task::spawn_blocking(move || snapshot.save()).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!("empreinte de {address} non enregistrée : {error}"),
            Err(error) => tracing::warn!("empreinte de {address} non enregistrée : {error}"),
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

/// Messages que seul le gestionnaire envoie : authentification et vocal
/// (F07 et la renégociation en dépendent).
fn is_reserved(message: &ClientMessage) -> bool {
    match message {
        ClientMessage::Auth { .. }
        | ClientMessage::JoinVoice { .. }
        | ClientMessage::LeaveVoice
        | ClientMessage::SdpOffer { .. }
        | ClientMessage::SdpAnswer { .. }
        | ClientMessage::IceCandidate { .. } => true,
        ClientMessage::RedeemAdminToken { .. }
        | ClientMessage::CreateCategory { .. }
        | ClientMessage::RenameCategory { .. }
        | ClientMessage::MoveCategory { .. }
        | ClientMessage::DeleteCategory { .. }
        | ClientMessage::CreateChannel { .. }
        | ClientMessage::RenameChannel { .. }
        | ClientMessage::MoveChannel { .. }
        | ClientMessage::DeleteChannel { .. }
        | ClientMessage::SetChannelBitrate { .. }
        | ClientMessage::SetChannelHistory { .. }
        | ClientMessage::SetChannelAudience { .. }
        | ClientMessage::SetSpeaking { .. }
        | ClientMessage::SendMessage { .. }
        | ClientMessage::EditMessage { .. }
        | ClientMessage::DeleteMessage { .. }
        | ClientMessage::FetchHistory { .. }
        | ClientMessage::MarkRead { .. }
        | ClientMessage::Kick { .. }
        | ClientMessage::Ban { .. }
        | ClientMessage::Unban { .. }
        | ClientMessage::SetRole { .. }
        | ClientMessage::SetServerName { .. }
        | ClientMessage::SetServerPassword { .. }
        | ClientMessage::GetConfig
        | ClientMessage::PlanConfig { .. }
        | ClientMessage::ApplyConfig { .. } => false,
    }
}

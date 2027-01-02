//! Multi-server manager (F06–F08): one connection per added
//! server, each with its [`ServerState`], a stream of events tagged
//! by server, a single active voice channel across all servers, and
//! automatic reconnection with return to the last voice channel.
//!
//! Each connection lives in its own task and talks to the manager by
//! messages. The manager applies the events to each server's
//! state when the application reads them with [`ServerManager::next_event`]:
//! it must therefore be read continuously.
//!
//! Voice frames go through [`VoiceIo`], independently of the server:
//! the audio chain plugs into it once and for all.

mod backoff;
mod chat;
mod events;
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "driven by the transfers of `app` (`share`)")
)]
pub(crate) mod files;
mod known_writer;
mod link;
#[cfg(test)]
mod live_tests;
mod options;
mod outgoing;
mod passwords;
mod policy;
mod recovery;
#[cfg_attr(not(feature = "share"), allow(dead_code, reason = "asked by `app`"))]
pub(crate) mod replies;
mod reserved;
#[cfg(feature = "share")]
mod screen;
mod status;
mod voice_target;

use std::collections::BTreeMap;
use std::sync::Arc;

use disvoice_protocol::{ChannelId, ClientMessage, SelfVoice, Status};
use tokio::sync::{broadcast, mpsc, oneshot, watch};

use crate::address::ServerAddress;
use crate::connection::ConnectRequest;
use crate::cut::CutRequests;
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
#[cfg(test)]
pub(crate) use link::SentProbe;
use link::{LinkCommand, LinkEvent, LinkHandle, LinkShared};
pub use options::ManagerOptions;
pub use policy::{ConnectionStatus, Outdated, RetryCause, StopReason, UnusableAddress};
use reserved::sendable;
use voice_target::VoiceTarget;
#[cfg_attr(not(feature = "share"), allow(unused_imports))]
pub(crate) use {files::FileAccess, files::PendingUpload, replies::PendingReply};

/// Received voice frames waiting to be played (one second of five speakers).
const INCOMING_FRAMES: usize = 256;

/// Frames to send waiting, per server.
const OUTGOING_FRAMES: usize = 64;

/// The server is already added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("server already added ({0})")]
pub struct AlreadyAdded(pub ServerId);

/// Added server and what we know about it.
struct Entry {
    address: ServerAddress,
    /// What the user typed, password (typed or kept) included:
    /// enough to restart the connection (new password, new
    /// certificate accepted).
    request: ConnectRequest,
    /// Fingerprint of an invitation link, pinned as long as the server has no
    /// recorded fingerprint (F107).
    invite_pin: Option<Fingerprint>,
    link: LinkHandle,
    status: ConnectionStatus,
    state: Option<ServerState>,
    /// Access to the files of the open session (F229); `None` between
    /// two sessions.
    files: Option<FileAccess>,
    /// Local address of the last established connection (`screen` session).
    #[cfg(feature = "share")]
    local_ip: Option<std::net::IpAddr>,
}

/// Connections to several servers at once (F06).
pub struct ServerManager {
    shared: LinkShared,
    known: KnownServers,
    known_writer: known_writer::KnownWriter,
    /// Kept passwords (F130); `None`: none is kept.
    passwords: Option<passwords::PasswordStore>,
    servers: BTreeMap<ServerId, Entry>,
    events: mpsc::UnboundedReceiver<(ServerId, LinkEvent)>,
    voice: VoiceTarget,
    active: watch::Sender<Option<ServerId>>,
    self_voice: watch::Sender<SelfVoice>,
    /// Status of the moment (F287), sent in `auth` and by `set_status`.
    status: watch::Sender<Status>,
    next_id: u32,
}

impl ServerManager {
    /// Empty manager; also returns the voice frame channels. Certificates
    /// are pinned in `known` (saved at each new
    /// pinning).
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
        let (status, status_rx) = watch::channel(Status::Online);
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
            status: status_rx,
            cuts: CutRequests::default(),
            #[cfg(test)]
            probe: SentProbe::default(),
        };
        let manager = Self {
            shared,
            known,
            known_writer: known_writer::KnownWriter::default(),
            passwords: None,
            servers: BTreeMap::new(),
            events,
            voice: VoiceTarget::default(),
            active,
            self_voice,
            status,
            next_id: 1,
        };
        let io = VoiceIo {
            outgoing: VoiceSender::new(frames_out),
            incoming,
        };
        (manager, io)
    }

    /// Adds a server and starts connecting to it (F01). With no typed
    /// password, the kept one is sent (F130); it stays in memory for
    /// reconnections.
    pub fn add_server(&mut self, request: ConnectRequest) -> Result<ServerId, AlreadyAdded> {
        self.add_server_pinned(request, None)
    }

    /// Like [`Self::add_server`], with the fingerprint of an invitation link
    /// (F107): pinned from the first connection, without alert, another
    /// certificate stopping the connection. A fingerprint already saved
    /// for this address takes precedence: never silently replaced.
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
            files: None,
            #[cfg(feature = "share")]
            local_ip: None,
        };
        self.servers.insert(id, entry);
        Ok(id)
    }

    /// Disconnects from a server and forgets it, kept password included
    /// (F132); `false` if it was unknown.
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

    /// Server added at this address.
    pub fn find(&self, address: &ServerAddress) -> Option<ServerId> {
        self.servers
            .iter()
            .find(|(_, entry)| entry.address == *address)
            .map(|(id, _)| *id)
    }

    /// Fingerprint saved for this address (F104, F107).
    pub fn pinned(&self, address: &ServerAddress) -> Option<Fingerprint> {
        self.known.pinned(address)
    }

    /// Added servers, in order of addition.
    pub fn servers(&self) -> impl Iterator<Item = (ServerId, &ServerAddress)> {
        self.servers.iter().map(|(id, entry)| (*id, &entry.address))
    }

    /// State of the connection to a server.
    pub fn status(&self, id: ServerId) -> Option<&ConnectionStatus> {
        self.servers.get(&id).map(|entry| &entry.status)
    }

    /// Server state, once connected (kept during a reconnection).
    pub fn state(&self, id: ServerId) -> Option<&ServerState> {
        self.servers.get(&id)?.state.as_ref()
    }

    /// Canal vocal actif, tous serveurs confondus (F07).
    pub fn active_voice(&self) -> Option<(ServerId, ChannelId)> {
        self.voice.current()
    }

    /// Joins a voice channel; the active channel of another server is
    /// left first (F07). On a server being reconnected, the channel is
    /// joined as soon as the connection returns.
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
        // From now on, only the new server sends and returns frames.
        self.publish_active();
        if !entry.link.send(LinkCommand::JoinVoice(channel)) {
            self.voice.lost(id);
            self.publish_active();
            return Err(RequestError::NotConnected);
        }
        Ok(())
    }

    /// Leaves the active voice channel, if there is one.
    pub fn leave_voice(&mut self) {
        if let Some(server) = self.voice.leave()
            && let Some(entry) = self.servers.get(&server)
        {
            entry.link.send(LinkCommand::LeaveVoice);
        }
        self.publish_active();
    }

    /// Sends a request to a server (chat, channels, administration...) and
    /// waits for its `ack`. Authentication and voice signalling are
    /// reserved for the manager (`Reserved`); a value this version does not
    /// know is not sent (`UnknownValue`).
    pub async fn request(&self, id: ServerId, message: ClientMessage) -> Result<(), RequestError> {
        self.submit(id, message)?.await
    }

    /// Sends a request without waiting for the response: the response is read
    /// on the returned [`PendingRequest`], while the manager
    /// keeps reading events.
    pub fn submit(
        &self,
        id: ServerId,
        message: ClientMessage,
    ) -> Result<PendingRequest, RequestError> {
        let message = sendable(message)?;
        let entry = self.servers.get(&id).ok_or(RequestError::UnknownServer)?;
        let (reply, response) = oneshot::channel();
        if !entry.link.send(LinkCommand::Request { message, reply }) {
            return Err(RequestError::NotConnected);
        }
        Ok(PendingRequest(response))
    }

    /// Next event of one of the servers, after applying it to its
    /// state; `None` does not happen as long as the manager exists. Cancel
    /// safe: an event is applied and returned without waiting.
    pub async fn next_event(&mut self) -> Option<ServerEvent> {
        loop {
            let (server, event) = self.events.recv().await?;
            if let Some(kind) = self.apply(server, event) {
                return Some(ServerEvent { server, kind });
            }
        }
    }

    /// Closes all connections, and waits for the kept passwords to be
    /// written.
    pub async fn shutdown(mut self) {
        self.disconnect_all().await;
        if let Some(store) = self.passwords.take() {
            store.close().await;
        }
    }

    /// Closes every connection, the voice with it, and forgets the servers
    /// (F356); the pinned fingerprints are written.
    pub async fn disconnect_all(&mut self) {
        for (_, entry) in std::mem::take(&mut self.servers) {
            entry.link.stop().await;
        }
        self.flush_known().await;
    }

    /// Applies a connection event; `None` for a removed server
    /// or an event of no interest to the application.
    fn apply(&mut self, server: ServerId, event: LinkEvent) -> Option<ServerEventKind> {
        self.track_password(server, &event);
        let entry = self.servers.get_mut(&server)?;
        let kind = match event {
            LinkEvent::Status(status) => {
                if status != ConnectionStatus::Connected {
                    entry.session_lost();
                }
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
                life,
                #[cfg(feature = "share")]
                local_ip,
            } => {
                entry.state = Some(ServerState::from_welcome(&welcome));
                entry.files = Some(FileAccess {
                    address: entry.address.clone(),
                    fingerprint,
                    token: welcome.file_token,
                    life,
                });
                #[cfg(feature = "share")]
                {
                    entry.local_ip = local_ip;
                }
                let address = entry.address.clone();
                self.pin(&address, fingerprint);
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
            LinkEvent::PasswordSet(_) | LinkEvent::Settled(_) => return None,
        };
        Some(kind)
    }
}

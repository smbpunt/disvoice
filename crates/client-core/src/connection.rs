//! Connexion à un serveur : TCP, TLS épinglé, WebSocket, authentification
//! par défi signé, puis échange de messages.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{
    AdminToken, ClientFrame, ClientMessage, ErrorCode, MAX_FRAME_BYTES, Nickname, PROTOCOL_VERSION,
    RequestId, Role, ServerMessage, ServerPassword, ServerSnapshot, UserId,
};
use futures_util::{SinkExt, StreamExt};
use rustls::pki_types::ServerName;
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

use crate::address::ServerAddress;
use crate::fingerprint::Fingerprint;
use crate::identity::Identity;
use crate::known_servers::{KnownServers, KnownServersError};
use crate::tls::client_config;

mod exchange;

/// Délai maximal pour établir la connexion et s'authentifier.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

type Ws = WebSocketStream<TlsStream<TcpStream>>;

/// Ce que l'utilisateur saisit pour se connecter (F01).
#[derive(Debug, Clone)]
pub struct ConnectRequest {
    /// Hôte et port.
    pub address: ServerAddress,
    /// Pseudo.
    pub nickname: Nickname,
    /// Mot de passe serveur, si le serveur en demande un.
    pub password: Option<ServerPassword>,
}

/// Échec de connexion.
#[derive(Debug, thiserror::Error)]
pub enum ConnectError {
    /// Réseau.
    #[error("réseau : {0}")]
    Io(#[from] std::io::Error),
    /// Poignée de main TLS.
    #[error("TLS : {0}")]
    Tls(#[from] rustls::Error),
    /// Le certificat du serveur a changé depuis la première connexion :
    /// possible usurpation. Aucune donnée n'a été envoyée.
    #[error("le certificat du serveur a changé (épinglé {expected}, présenté {presented})")]
    CertificateChanged {
        /// Empreinte épinglée.
        expected: Fingerprint,
        /// Empreinte présentée.
        presented: Fingerprint,
    },
    /// Le serveur a refusé la connexion (mot de passe, pseudo, bannissement…).
    #[error("refusé par le serveur : {0:?}")]
    Rejected(ErrorCode),
    /// Le serveur parle une autre version du protocole.
    #[error("version de protocole du serveur {server}, attendue {PROTOCOL_VERSION}")]
    UnsupportedVersion {
        /// Version du serveur.
        server: u32,
    },
    /// Nom d'hôte inutilisable pour TLS.
    #[error("nom d'hôte invalide : {0}")]
    InvalidHost(String),
    /// Le serveur n'a présenté aucun certificat.
    #[error("le serveur n'a présenté aucun certificat")]
    MissingCertificate,
    /// Le serveur n'a pas répondu à temps.
    #[error("délai de connexion dépassé")]
    Timeout,
    /// Mémorisation de l'empreinte.
    #[error(transparent)]
    KnownServers(#[from] KnownServersError),
    /// Échange WebSocket.
    #[error(transparent)]
    Connection(#[from] ConnectionError),
}

/// Erreur sur une connexion établie.
#[derive(Debug, thiserror::Error)]
pub enum ConnectionError {
    /// Échange WebSocket.
    #[error("WebSocket : {0}")]
    WebSocket(#[from] tokio_tungstenite::tungstenite::Error),
    /// La connexion est fermée.
    #[error("connexion fermée")]
    Closed,
    /// Message inattendu ou illisible.
    #[error("protocole : {0}")]
    Protocol(String),
    /// Le serveur a refusé la requête.
    #[error("refusé par le serveur : {0:?}")]
    Rejected(ErrorCode),
}

/// Accueil du serveur après authentification.
#[derive(Debug, Clone)]
pub struct Welcome {
    /// Identifiant attribué par le serveur.
    pub user_id: UserId,
    /// Rôle sur ce serveur.
    pub role: Role,
    /// État du serveur.
    pub server: ServerSnapshot,
}

/// WebSocket ouvert et numérotation des requêtes.
struct Channel {
    ws: Ws,
    next_request: u32,
}

/// Connexion authentifiée à un serveur.
pub struct Connection {
    channel: Channel,
    pending: VecDeque<ServerMessage>,
    welcome: Welcome,
    fingerprint: Fingerprint,
}

/// Se connecte et s'authentifie. À la première connexion, l'empreinte du
/// certificat est épinglée dans `known` (et enregistrée) ; si elle change
/// ensuite, la connexion est refusée avec `CertificateChanged`.
pub async fn connect(
    request: &ConnectRequest,
    identity: &Identity,
    known: &mut KnownServers,
) -> Result<Connection, ConnectError> {
    tokio::time::timeout(CONNECT_TIMEOUT, connect_inner(request, identity, known))
        .await
        .map_err(|_| ConnectError::Timeout)?
}

async fn connect_inner(
    request: &ConnectRequest,
    identity: &Identity,
    known: &mut KnownServers,
) -> Result<Connection, ConnectError> {
    let address = &request.address;
    let pinned = known.pinned(address);
    let (ws, fingerprint) = open(address, pinned).await?;
    if pinned.is_none() {
        known.trust(address, fingerprint);
        let snapshot = known.clone();
        tokio::task::spawn_blocking(move || snapshot.save())
            .await
            .map_err(|error| ConnectError::Io(std::io::Error::other(error)))??;
    }
    let mut channel = Channel {
        ws,
        next_request: 1,
    };
    let welcome = authenticate(&mut channel, request, identity).await?;
    Ok(Connection {
        channel,
        pending: VecDeque::new(),
        welcome,
        fingerprint,
    })
}

/// TCP, TLS épinglé, puis WebSocket.
async fn open(
    address: &ServerAddress,
    pinned: Option<Fingerprint>,
) -> Result<(Ws, Fingerprint), ConnectError> {
    let tcp = TcpStream::connect((address.host(), address.port())).await?;
    let (config, presented) = client_config(pinned)?;
    let server_name = ServerName::try_from(address.host().to_owned())
        .map_err(|_| ConnectError::InvalidHost(address.host().to_owned()))?;
    let tls = match TlsConnector::from(Arc::new(config))
        .connect(server_name, tcp)
        .await
    {
        Ok(tls) => tls,
        Err(error) => {
            return Err(match (pinned, presented.get().copied()) {
                (Some(expected), Some(presented)) if expected != presented => {
                    ConnectError::CertificateChanged {
                        expected,
                        presented,
                    }
                }
                _ => ConnectError::Io(error),
            });
        }
    };
    let fingerprint = presented
        .get()
        .copied()
        .ok_or(ConnectError::MissingCertificate)?;
    let url = format!("wss://{address}/");
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME_BYTES))
        .max_frame_size(Some(MAX_FRAME_BYTES));
    let (ws, _) = tokio_tungstenite::client_async_with_config(url, tls, Some(config))
        .await
        .map_err(ConnectionError::from)?;
    Ok((ws, fingerprint))
}

/// Répond au défi du serveur et attend l'accueil.
async fn authenticate(
    channel: &mut Channel,
    request: &ConnectRequest,
    identity: &Identity,
) -> Result<Welcome, ConnectError> {
    let challenge = match channel.receive().await? {
        ServerMessage::Hello {
            protocol_version,
            challenge,
            ..
        } => {
            if protocol_version != PROTOCOL_VERSION {
                return Err(ConnectError::UnsupportedVersion {
                    server: protocol_version,
                });
            }
            challenge
        }
        ServerMessage::Error { error, .. } => return Err(ConnectError::Rejected(error)),
        other => return Err(unexpected(&other).into()),
    };
    channel
        .send(ClientMessage::Auth {
            protocol_version: PROTOCOL_VERSION,
            public_key: identity.public_key(),
            nickname: request.nickname.clone(),
            password: request.password.clone(),
            signature: identity.sign_challenge(&challenge),
        })
        .await?;
    match channel.receive().await? {
        ServerMessage::Welcome {
            user_id,
            role,
            server,
        } => Ok(Welcome {
            user_id,
            role,
            server,
        }),
        ServerMessage::Error { error, .. } => Err(ConnectError::Rejected(error)),
        other => Err(unexpected(&other).into()),
    }
}

impl Connection {
    /// Accueil reçu à la connexion.
    pub fn welcome(&self) -> &Welcome {
        &self.welcome
    }

    /// Empreinte du certificat du serveur.
    pub fn certificate_fingerprint(&self) -> Fingerprint {
        self.fingerprint
    }

    /// Envoie un message ; rend le numéro de requête, repris dans une
    /// éventuelle erreur du serveur.
    pub async fn send(&mut self, message: ClientMessage) -> Result<RequestId, ConnectionError> {
        self.channel.send(message).await
    }

    /// Prochain message du serveur.
    pub async fn next_message(&mut self) -> Result<ServerMessage, ConnectionError> {
        match self.pending.pop_front() {
            Some(message) => Ok(message),
            None => self.channel.receive().await,
        }
    }

    /// Saisit le jeton admin du premier démarrage (F42) ; rend le nouveau
    /// rôle. Les autres messages reçus entre-temps restent disponibles via
    /// `next_message`.
    pub async fn redeem_admin_token(&mut self, token: AdminToken) -> Result<Role, ConnectionError> {
        let request_id = self.send(ClientMessage::RedeemAdminToken { token }).await?;
        loop {
            match self.channel.receive().await? {
                ServerMessage::Ack { request_id: id } if id == request_id => {
                    self.welcome.role = Role::Admin;
                    return Ok(Role::Admin);
                }
                ServerMessage::Error {
                    request_id: Some(id),
                    error,
                } if id == request_id => return Err(ConnectionError::Rejected(error)),
                other => self.pending.push_back(other),
            }
        }
    }

    /// Ferme proprement la connexion.
    pub async fn close(mut self) -> Result<(), ConnectionError> {
        self.channel.ws.close(None).await?;
        Ok(())
    }
}

impl Channel {
    async fn send(&mut self, message: ClientMessage) -> Result<RequestId, ConnectionError> {
        let request_id = RequestId(self.next_request);
        self.next_request = self.next_request.wrapping_add(1);
        let frame = ClientFrame {
            request_id,
            message,
        };
        let text = serde_json::to_string(&frame)
            .map_err(|error| ConnectionError::Protocol(error.to_string()))?;
        self.ws.send(Message::text(text)).await?;
        Ok(request_id)
    }

    async fn receive(&mut self) -> Result<ServerMessage, ConnectionError> {
        loop {
            let message = self.ws.next().await.ok_or(ConnectionError::Closed)??;
            return match message {
                Message::Text(text) => serde_json::from_str(text.as_str())
                    .map_err(|error| ConnectionError::Protocol(error.to_string())),
                Message::Close(_) => Err(ConnectionError::Closed),
                Message::Binary(_) => {
                    Err(ConnectionError::Protocol("trame binaire inattendue".into()))
                }
                Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => continue,
            };
        }
    }
}

fn unexpected(message: &ServerMessage) -> ConnectionError {
    ConnectionError::Protocol(format!("message inattendu : {message:?}"))
}

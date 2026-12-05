//! Connexion à un serveur : TCP, TLS épinglé, WebSocket, authentification
//! par défi signé, puis échange de messages.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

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

/// Ce que l'utilisateur saisit pour se connecter (F01). Son `Debug` ne
/// montre pas le mot de passe (F132).
#[derive(Clone)]
pub struct ConnectRequest {
    /// Hôte et port.
    pub address: ServerAddress,
    /// Pseudo.
    pub nickname: Nickname,
    /// Mot de passe serveur, si le serveur en demande un.
    pub password: Option<ServerPassword>,
}

impl std::fmt::Debug for ConnectRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let password = self.password.as_ref().map(|_| "…");
        f.debug_struct("ConnectRequest")
            .field("address", &self.address)
            .field("nickname", &self.nickname)
            .field("password", &password)
            .finish()
    }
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
    /// Dernière trame reçue, quelle qu'elle soit (pong compris).
    last_received: Instant,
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
    let address = &request.address;
    let pinned = known.pinned(address);
    let connection = connect_pinned(request, identity, pinned).await?;
    if pinned.is_none() {
        known.trust(address, connection.fingerprint);
        let snapshot = known.clone();
        tokio::task::spawn_blocking(move || snapshot.save())
            .await
            .map_err(|error| ConnectError::Io(std::io::Error::other(error)))??;
    }
    Ok(connection)
}

/// Se connecte et s'authentifie avec une empreinte épinglée connue (ou
/// aucune à la première connexion), sans toucher aux fichiers : c'est à
/// l'appelant d'épingler `Connection::certificate_fingerprint`. Même délai
/// maximal que [`connect`].
pub(crate) async fn connect_pinned(
    request: &ConnectRequest,
    identity: &Identity,
    pinned: Option<Fingerprint>,
) -> Result<Connection, ConnectError> {
    let connecting = async {
        let (ws, fingerprint) = open(&request.address, pinned).await?;
        let mut channel = Channel {
            ws,
            next_request: 1,
            last_received: Instant::now(),
        };
        let welcome = authenticate(&mut channel, request, identity).await?;
        Ok(Connection {
            channel,
            pending: VecDeque::new(),
            welcome,
            fingerprint,
        })
    };
    tokio::time::timeout(CONNECT_TIMEOUT, connecting)
        .await
        .map_err(|_| ConnectError::Timeout)?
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
        // Avant l'authentification, tout autre message viole le protocole :
        // un nouveau message n'a rien à décider ici.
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
        // Seuls `welcome` ou `error` peuvent répondre à `auth`.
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

    /// Adresse locale de la connexion : l'interface par laquelle on joint
    /// le serveur, utilisée pour le transport vocal.
    pub fn local_addr(&self) -> std::io::Result<std::net::SocketAddr> {
        self.channel.ws.get_ref().get_ref().0.local_addr()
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
        self.request(ClientMessage::RedeemAdminToken { token })
            .await?;
        self.welcome.role = Role::Admin;
        Ok(Role::Admin)
    }

    /// Envoie un ping WebSocket : le pong du serveur prouve que la
    /// connexion vit (voir [`Self::idle_for`]).
    pub(crate) async fn ping(&mut self) -> Result<(), ConnectionError> {
        self.channel
            .ws
            .send(Message::Ping(Vec::new().into()))
            .await?;
        Ok(())
    }

    /// Temps écoulé depuis la dernière trame reçue du serveur.
    pub(crate) fn idle_for(&self) -> Duration {
        self.channel.last_received.elapsed()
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
            self.last_received = Instant::now();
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

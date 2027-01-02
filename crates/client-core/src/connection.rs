//! Connection to a server: TCP, pinned TLS, WebSocket, authentication
//! by signed challenge, then message exchange.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{
    AdminToken, AuthRequest, BlockedIds, ClientMessage, DirectPolicy, ErrorCode, FileToken,
    MAX_STATE_FRAME_BYTES, Nickname, OLDEST_PROTOCOL_VERSION, PROTOCOL_VERSION, RequestId,
    ServerMessage, ServerPassword, ServerSnapshot, Status, UserId, is_accepted_version,
};
use rustls::pki_types::ServerName;
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

use crate::address::ServerAddress;
use crate::fingerprint::Fingerprint;
use crate::identity::Identity;
use crate::known_servers::{KnownServers, KnownServersError};
use crate::tls::client_config;

mod channel;
mod exchange;

use channel::Channel;

/// Maximum delay to establish the connection and authenticate.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

type Ws = WebSocketStream<TlsStream<TcpStream>>;

/// What the user types to connect (F01). Its `Debug` does not
/// show the password (F132).
#[derive(Clone)]
pub struct ConnectRequest {
    /// Host and port.
    pub address: ServerAddress,
    /// Pseudo.
    pub nickname: Nickname,
    /// Server password, if the server asks for one.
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

/// Connection failure.
#[derive(Debug, thiserror::Error)]
pub enum ConnectError {
    /// Network.
    #[error("network: {0}")]
    Io(#[from] std::io::Error),
    /// TLS handshake.
    #[error("TLS : {0}")]
    Tls(#[from] rustls::Error),
    /// The server's certificate changed since the first connection:
    /// possible impersonation. No data was sent.
    #[error("server certificate changed (pinned {expected}, presented {presented})")]
    CertificateChanged {
        /// Pinned fingerprint.
        expected: Fingerprint,
        /// Fingerprint presented.
        presented: Fingerprint,
    },
    /// The server refused the connection (password, nickname, ban...).
    #[error("refused by the server: {0:?}")]
    Rejected(ErrorCode),
    /// The server speaks a protocol version too old for this client: it is
    /// the one to update (F623).
    #[error("server protocol version {server}, {OLDEST_PROTOCOL_VERSION} at least expected")]
    UnsupportedVersion {
        /// Server version.
        server: u32,
    },
    /// Host name unusable for TLS.
    #[error("invalid host name: {0}")]
    InvalidHost(String),
    /// The server presented no certificate.
    #[error("the server presented no certificate")]
    MissingCertificate,
    /// The server did not answer in time.
    #[error("connection timed out")]
    Timeout,
    /// Fingerprint storage.
    #[error(transparent)]
    KnownServers(#[from] KnownServersError),
    /// WebSocket exchange.
    #[error(transparent)]
    Connection(#[from] ConnectionError),
}

/// Error on an established connection.
#[derive(Debug, thiserror::Error)]
pub enum ConnectionError {
    /// WebSocket exchange.
    #[error("WebSocket : {0}")]
    WebSocket(#[from] tokio_tungstenite::tungstenite::Error),
    /// The connection is closed.
    #[error("connexion fermée")]
    Closed,
    /// Unexpected or unreadable message.
    #[error("protocole : {0}")]
    Protocol(String),
    /// The server refused the request.
    #[error("refusé par le serveur : {0:?}")]
    Rejected(ErrorCode),
}

/// Server welcome after authentication.
#[derive(Debug, Clone)]
pub struct Welcome {
    /// Identifier assigned by the server.
    pub user_id: UserId,
    /// My nickname on this server: the server's, which the client keeps
    /// in place of its own (F279).
    pub nickname: Nickname,
    /// Server state.
    pub server: ServerSnapshot,
    /// Token of this session for the file transfers (F230); its `Debug`
    /// hides it.
    pub file_token: FileToken,
    /// Do I accept new direct messages (F339)?
    pub direct_policy: DirectPolicy,
    /// Members I blocked (F335).
    pub blocked: BlockedIds,
}

/// Authenticated connection to a server.
pub struct Connection {
    channel: Channel,
    pending: VecDeque<ServerMessage>,
    welcome: Welcome,
    fingerprint: Fingerprint,
}

/// Connects and authenticates. On the first connection, the certificate
/// fingerprint is pinned in `known` (and saved); if it changes
/// afterwards, the connection is refused with `CertificateChanged`.
pub async fn connect(
    request: &ConnectRequest,
    identity: &Identity,
    known: &mut KnownServers,
) -> Result<Connection, ConnectError> {
    let address = &request.address;
    let pinned = known.pinned(address);
    // The bot, the MCP and the command line connect "Online"; the client
    // goes through its manager, which sends the status of the moment.
    let connection = connect_pinned(request, identity, pinned, Status::Online).await?;
    if pinned.is_none() {
        known.trust(address, connection.fingerprint);
        let snapshot = known.clone();
        tokio::task::spawn_blocking(move || snapshot.save())
            .await
            .map_err(|error| ConnectError::Io(std::io::Error::other(error)))??;
    }
    Ok(connection)
}

/// Connects and authenticates with a known pinned fingerprint (or
/// none on the first connection), without touching files: the caller
/// must pin `Connection::certificate_fingerprint`. `status` is the status
/// of the session from its opening (`auth.status`, F287). Same maximum
/// delay as [`connect`].
pub(crate) async fn connect_pinned(
    request: &ConnectRequest,
    identity: &Identity,
    pinned: Option<Fingerprint>,
    status: Status,
) -> Result<Connection, ConnectError> {
    let connecting = async {
        let (ws, fingerprint) = open(&request.address, pinned).await?;
        let mut channel = Channel::new(ws);
        let welcome = authenticate(&mut channel, request, (identity, &fingerprint), status).await?;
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

/// TCP, pinned TLS, then WebSocket.
async fn open(
    address: &ServerAddress,
    pinned: Option<Fingerprint>,
) -> Result<(Ws, Fingerprint), ConnectError> {
    let tcp = crate::tcp::connect(address.host(), address.port()).await?;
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
        .max_message_size(Some(MAX_STATE_FRAME_BYTES))
        .max_frame_size(Some(MAX_STATE_FRAME_BYTES));
    let (ws, _) = tokio_tungstenite::client_async_with_config(url, tls, Some(config))
        .await
        .map_err(ConnectionError::from)?;
    Ok((ws, fingerprint))
}

/// Answers the server's challenge, for the certificate it showed, and waits
/// for the welcome.
async fn authenticate(
    channel: &mut Channel,
    request: &ConnectRequest,
    (identity, certificate): (&Identity, &Fingerprint),
    status: Status,
) -> Result<Welcome, ConnectError> {
    let challenge = match channel.receive().await? {
        ServerMessage::Hello {
            protocol_version,
            challenge,
            ..
        } => {
            // A newer server decides by itself if it takes this client.
            if !is_accepted_version(protocol_version) {
                return Err(ConnectError::UnsupportedVersion {
                    server: protocol_version,
                });
            }
            challenge
        }
        ServerMessage::Error { error, .. } => return Err(ConnectError::Rejected(error)),
        // Before authentication, any other message violates the protocol:
        // a new message has nothing to decide here.
        other => return Err(unexpected(&other).into()),
    };
    channel
        .send(ClientMessage::Auth(AuthRequest {
            protocol_version: PROTOCOL_VERSION,
            public_key: identity.public_key(),
            nickname: request.nickname.clone(),
            password: request.password.clone(),
            signature: identity.sign_challenge(&challenge, certificate),
            status,
        }))
        .await?;
    match channel.receive().await? {
        ServerMessage::Welcome(welcome) => Ok(Welcome {
            user_id: welcome.user_id,
            nickname: welcome.nickname,
            server: welcome.server,
            file_token: welcome.file_token,
            direct_policy: welcome.direct_policy,
            blocked: welcome.blocked,
        }),
        ServerMessage::Error { error, .. } => Err(ConnectError::Rejected(error)),
        // Only `welcome` or `error` can answer `auth`.
        other => Err(unexpected(&other).into()),
    }
}

impl Welcome {
    /// My role on this server.
    pub fn role(&self) -> Role {
        Role::mine(&self.server.roles)
    }
}

impl Connection {
    /// Welcome received at connection.
    pub fn welcome(&self) -> &Welcome {
        &self.welcome
    }

    /// Fingerprint of the server's certificate.
    pub fn certificate_fingerprint(&self) -> Fingerprint {
        self.fingerprint
    }

    /// Local address of the connection: the interface through which the
    /// server is reached, used for voice transport.
    pub fn local_addr(&self) -> std::io::Result<std::net::SocketAddr> {
        self.channel.ws.get_ref().get_ref().0.local_addr()
    }

    /// Sends a message; returns the request number, carried in any
    /// server error.
    pub async fn send(&mut self, message: ClientMessage) -> Result<RequestId, ConnectionError> {
        self.channel.send(message).await
    }

    /// Records in `probe` everything sent from now on (tests).
    #[cfg(test)]
    pub(crate) fn record_sent(&mut self, probe: crate::servers::SentProbe) {
        self.channel.probe = Some(probe);
    }

    /// Next message from the server.
    pub async fn next_message(&mut self) -> Result<ServerMessage, ConnectionError> {
        match self.pending.pop_front() {
            Some(message) => Ok(message),
            None => self.channel.receive().await,
        }
    }

    /// Enters the admin token of the first start (F42); returns the new
    /// role. Other messages received in the meantime, `roles_changed` among
    /// them, remain available via `next_message`.
    pub async fn redeem_admin_token(&mut self, token: AdminToken) -> Result<Role, ConnectionError> {
        self.request(ClientMessage::RedeemAdminToken { token })
            .await?;
        Ok(Role::Admin)
    }

    /// Sends a WebSocket ping: the server's pong proves that the
    /// connection is alive (see [`Self::idle_for`]).
    pub(crate) async fn ping(&mut self) -> Result<(), ConnectionError> {
        self.channel.ping().await
    }

    /// Time elapsed since the last frame received from the server.
    pub(crate) fn idle_for(&self) -> Duration {
        self.channel.last_received.elapsed()
    }

    /// Closes the connection cleanly.
    pub async fn close(mut self) -> Result<(), ConnectionError> {
        self.channel.ws.close(None).await?;
        Ok(())
    }
}

fn unexpected(message: &ServerMessage) -> ConnectionError {
    ConnectionError::Protocol(format!("message inattendu : {message:?}"))
}

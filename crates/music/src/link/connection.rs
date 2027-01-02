//! One connection to the server: TCP, TLS, WebSocket on `/music`, then the
//! messages of the protocol in both directions.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::companion::{CompanionRefusal, FromCompanion, ToCompanion};
use disvoice_protocol::{
    COMPANION_PATH, CompanionOrder, MAX_FRAME_BYTES, MessageReader, is_accepted_version,
};
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio::time::{Instant, timeout};
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{self, Message};

use super::tls::client_config;
use super::version;
use crate::key::CompanionKey;
use crate::settings::{ServerAddress, SettingError};

/// Longest wait for one address of the server, before the next one.
const ADDRESS_LIMIT: Duration = Duration::from_secs(5);

/// Longest wait for a message to leave.
const SEND_LIMIT: Duration = Duration::from_secs(10);

/// Why there is no connection, or no more. Never names an address.
#[derive(Debug, thiserror::Error)]
pub(super) enum LinkError {
    /// Network.
    #[error("network: {0}")]
    Io(#[from] io::Error),
    /// TLS.
    #[error("TLS: {0}")]
    Tls(#[from] rustls::Error),
    /// WebSocket.
    #[error("WebSocket: {0}")]
    WebSocket(#[from] tungstenite::Error),
    /// Name of the server unusable.
    #[error("address of the server: {0}")]
    Address(#[from] SettingError),
    /// The server closed the connection.
    #[error("closed by the server")]
    Closed,
    /// The server does not answer any more.
    #[error("no answer")]
    Silent,
    /// Not a message of the protocol, or not at this moment.
    #[error("unexpected message")]
    Unexpected,
    /// The server speaks a protocol version too old for this program (F623).
    #[error("server too old for this program, update the server")]
    OutdatedServer,
    /// The server refuses this program.
    #[error("refused: {}", explain(*.0))]
    Refused(CompanionRefusal),
    /// Another program with the same key took its place.
    #[error("replaced by another program with the same key")]
    Replaced,
}

/// What goes wrong, as the program reacts to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Trouble {
    /// The server is not there, or not any more.
    Unreached,
    /// The server is to be updated (F623).
    OldServer,
    /// This program is to be updated (F623).
    OldProgram,
    /// Refused for what the admin has to set right, or for a while.
    Refused,
    /// Another program took the place.
    Replaced,
}

impl LinkError {
    pub(super) fn trouble(&self) -> Trouble {
        match self {
            LinkError::Io(_)
            | LinkError::Tls(_)
            | LinkError::WebSocket(_)
            | LinkError::Address(_)
            | LinkError::Closed
            | LinkError::Silent
            | LinkError::Unexpected => Trouble::Unreached,
            LinkError::OutdatedServer => Trouble::OldServer,
            LinkError::Refused(
                CompanionRefusal::UnsupportedVersion | CompanionRefusal::Unknown,
            ) => Trouble::OldProgram,
            LinkError::Refused(
                CompanionRefusal::UnknownKey
                | CompanionRefusal::InvalidSignature
                | CompanionRefusal::TooManyAttempts,
            ) => Trouble::Refused,
            LinkError::Replaced => Trouble::Replaced,
        }
    }
}

/// What the admin has to do.
fn explain(reason: CompanionRefusal) -> &'static str {
    match reason {
        CompanionRefusal::UnsupportedVersion => "too old for the server, update this program",
        CompanionRefusal::UnknownKey => {
            "key not declared, put it in companion_key, section [playback] of the server file"
        }
        CompanionRefusal::InvalidSignature => {
            "wrong signature, something stands between this program and the server"
        }
        CompanionRefusal::TooManyAttempts => "too many attempts, the server wants a pause",
        CompanionRefusal::Unknown => "for a reason of a newer version, update this program",
    }
}

/// Open connection.
pub(super) struct Connection {
    ws: WebSocketStream<TlsStream<TcpStream>>,
    certificate: [u8; 32],
    reader: MessageReader,
    last_received: Instant,
}

impl Connection {
    /// Connects, without proving anything yet.
    pub(super) async fn open(address: &ServerAddress) -> Result<Self, LinkError> {
        let tcp = connect_tcp(address).await?;
        tcp.set_nodelay(true)?;
        let (config, seen) = client_config()?;
        let tls = TlsConnector::from(Arc::new(config))
            .connect(address.tls_name()?, tcp)
            .await?;
        let certificate = *seen.get().ok_or(LinkError::Unexpected)?;
        let limits = WebSocketConfig::default()
            .max_message_size(Some(MAX_FRAME_BYTES))
            .max_frame_size(Some(MAX_FRAME_BYTES));
        let url = format!("wss://{address}{COMPANION_PATH}");
        let (ws, _) = tokio_tungstenite::client_async_with_config(url, tls, Some(limits)).await?;
        Ok(Self {
            ws,
            certificate,
            reader: MessageReader::default(),
            last_received: Instant::now(),
        })
    }

    /// Answers the challenge of the server, and waits for its agreement.
    pub(super) async fn authenticate(&mut self, key: &CompanionKey) -> Result<(), LinkError> {
        let challenge = match self.receive_known().await? {
            // Nothing is signed for a server too old; a newer one decides by
            // itself if it takes this program.
            ToCompanion::Hello {
                protocol_version, ..
            } if !is_accepted_version(protocol_version) => {
                return Err(LinkError::OutdatedServer);
            }
            ToCompanion::Hello { challenge, .. } => challenge,
            ToCompanion::Refused { reason } => return Err(LinkError::Refused(reason)),
            ToCompanion::Accepted
            | ToCompanion::Replaced
            | ToCompanion::Describe { .. }
            | ToCompanion::Search { .. }
            | ToCompanion::List { .. }
            | ToCompanion::Open { .. }
            | ToCompanion::Read { .. }
            | ToCompanion::Close { .. } => return Err(LinkError::Unexpected),
        };
        let auth = key.prove(&challenge, &self.certificate, version()?);
        self.send(&FromCompanion::Auth(auth)).await?;
        match self.receive_known().await? {
            ToCompanion::Accepted => Ok(()),
            ToCompanion::Refused { reason } => Err(LinkError::Refused(reason)),
            ToCompanion::Replaced => Err(LinkError::Replaced),
            ToCompanion::Hello { .. }
            | ToCompanion::Describe { .. }
            | ToCompanion::Search { .. }
            | ToCompanion::List { .. }
            | ToCompanion::Open { .. }
            | ToCompanion::Read { .. }
            | ToCompanion::Close { .. } => Err(LinkError::Unexpected),
        }
    }

    /// Next message that this version knows: before the program is accepted,
    /// nothing else waits for an answer.
    async fn receive_known(&mut self) -> Result<ToCompanion, LinkError> {
        loop {
            match self.receive().await? {
                CompanionOrder::Known(message) => return Ok(message),
                CompanionOrder::UnknownRequest(_) => {}
            }
        }
    }

    /// Next message of the server to act on: those that this version does not
    /// know are passed over, unless they wait for an answer (F622). Can be
    /// abandoned without losing any.
    pub(super) async fn receive(&mut self) -> Result<CompanionOrder, LinkError> {
        loop {
            let message = self.ws.next().await.ok_or(LinkError::Closed)??;
            self.last_received = Instant::now();
            match message {
                Message::Text(text) => {
                    let read = self.reader.read_to_companion(&text);
                    if let Some(order) = read.map_err(|_| LinkError::Unexpected)? {
                        return Ok(order);
                    }
                }
                Message::Binary(_) => return Err(LinkError::Unexpected),
                Message::Close(_) => return Err(LinkError::Closed),
                Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => {}
            }
        }
    }

    /// Sends a message.
    pub(super) async fn send(&mut self, message: &FromCompanion) -> Result<(), LinkError> {
        let text = serde_json::to_string(message).map_err(io::Error::other)?;
        self.write(Message::text(text)).await
    }

    /// Sends a block of music, already written.
    pub(super) async fn send_block(&mut self, block: Vec<u8>) -> Result<(), LinkError> {
        self.write(Message::binary(block)).await
    }

    /// Asks the server for a sign of life.
    pub(super) async fn ping(&mut self) -> Result<(), LinkError> {
        self.write(Message::Ping(Vec::new().into())).await
    }

    /// Time since the server last said anything.
    pub(super) fn silence(&self) -> Duration {
        self.last_received.elapsed()
    }

    async fn write(&mut self, message: Message) -> Result<(), LinkError> {
        timeout(SEND_LIMIT, self.ws.send(message))
            .await
            .map_err(|_| LinkError::Silent)??;
        Ok(())
    }
}

/// Tries each address of the server in turn: one that never answers does
/// not hide the others.
async fn connect_tcp(address: &ServerAddress) -> io::Result<TcpStream> {
    let mut last = io::Error::other("the name of the server has no address");
    for target in tokio::net::lookup_host((address.host(), address.port())).await? {
        match timeout(ADDRESS_LIMIT, TcpStream::connect(target)).await {
            Ok(Ok(stream)) => return Ok(stream),
            Ok(Err(error)) => last = error,
            Err(_) => last = io::ErrorKind::TimedOut.into(),
        }
    }
    Err(last)
}

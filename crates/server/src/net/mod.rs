//! Network layer: TCP listening, TLS, WebSocket and session lifecycle.

pub(crate) mod dispatch;
pub(crate) mod handshake;
pub(crate) mod listener;
// T76 PROTOTYPE ONLY: HTTP router on the WebSocket port.
#[path = "../../examples/http_port/router/mod.rs"]
pub(crate) mod proto_http;
pub(crate) mod session;
pub(crate) mod tls;
pub(crate) mod transport;

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;

use disvoice_protocol::ErrorCode;
use tokio::sync::{mpsc, oneshot};
use tokio_rustls::TlsAcceptor;

use crate::clock::Clock;
use crate::config::NetworkConfig;
use crate::hub::{HubHandle, LayoutRevisions};
use crate::mirror::MirrorLink;
use crate::storage::Database;
use crate::voice::{MuteRevisions, VoiceHandle};

/// Dependencies shared by all sessions.
pub(crate) struct Context {
    /// Network read at startup (imposed public address included); the
    /// rest of the state lives in the database.
    pub(crate) network: NetworkConfig,
    /// Data folder (database, certificate, backups).
    pub(crate) data_dir: PathBuf,
    /// Access to the database.
    pub(crate) database: Database,
    /// Session registry.
    pub(crate) hub: HubHandle,
    /// Voice task (presence and WebRTC relay).
    pub(crate) voice: VoiceHandle,
    /// Layout numbers, in write order.
    pub(crate) layout_revisions: LayoutRevisions,
    /// Mic mute numbers, in write order.
    pub(crate) mute_revisions: MuteRevisions,
    /// Clock.
    pub(crate) clock: Arc<dyn Clock>,
    /// TLS acceptor.
    pub(crate) tls: TlsAcceptor,
    /// Counting of attempts by the listening loop (per-IP limit).
    pub(crate) attempts: mpsc::Sender<AttemptEvent>,
    /// Signal to the mirror file after a configuration change.
    pub(crate) mirror: MirrorLink,
    /// T76 PROTOTYPE ONLY: HTTP router settings and token registry.
    pub(crate) proto_http: Arc<proto_http::Settings>,
}

/// Login attempt event, addressed to the listening loop that
/// owns the limiter.
pub(crate) enum AttemptEvent {
    /// An address presents an `auth`: the attempt is counted in advance,
    /// or refused if the address is blocked.
    Begin {
        /// Address of the client.
        ip: IpAddr,
        /// Grant, or delay before being able to retry (seconds).
        reply: oneshot::Sender<Result<(), u64>>,
    },
    /// The opened attempt succeeded or was not suspicious.
    Forgive {
        /// Address of the client.
        ip: IpAddr,
    },
    /// Failure even before `auth` (unreadable frame, timeout…).
    Fail {
        /// Address of the client.
        ip: IpAddr,
    },
}

/// Logs an internal error and hides it from the client.
pub(crate) fn internal(error: impl std::fmt::Display) -> ErrorCode {
    tracing::error!("internal error: {error}");
    ErrorCode::Internal
}

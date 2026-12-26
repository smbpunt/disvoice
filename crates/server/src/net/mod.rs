//! Network layer: TCP listening, TLS, WebSocket and session lifecycle.

pub(crate) mod dispatch;
pub(crate) mod handshake;
mod http;
pub(crate) mod listener;
pub(crate) mod session;
pub(crate) mod tls;
mod track_receipts;
pub(crate) mod transport;

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;

use disvoice_protocol::ErrorCode;
use tokio::sync::{mpsc, oneshot};
use tokio_rustls::TlsAcceptor;

use crate::announcements::Announcements;
use crate::auth::password_work::PasswordWork;
use crate::clock::Clock;
use crate::config::NetworkConfig;
use crate::files::Files;
use crate::hub::{HubHandle, LayoutRevisions};
use crate::mirror::MirrorLink;
use crate::music::Music;
use crate::playback::{Launches, PlaybackHandle};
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
    /// Playback task (music and videos of the voice channels).
    pub(crate) playback: PlaybackHandle,
    /// Where the launches and the searches wait for YouTube.
    pub(crate) launches: Launches,
    /// The music program, connected or not.
    pub(crate) music: Music,
    /// Layout numbers, in write order.
    pub(crate) layout_revisions: LayoutRevisions,
    /// Mic mute numbers, in write order.
    pub(crate) mute_revisions: MuteRevisions,
    /// Turn of the announcements of the settings that several changes may
    /// tell at the same time (listed in `announcements`).
    pub(crate) announcements: Announcements,
    /// Clock.
    pub(crate) clock: Arc<dyn Clock>,
    /// Argon2 computations, a few at a time.
    pub(crate) passwords: PasswordWork,
    /// TLS acceptor.
    pub(crate) tls: TlsAcceptor,
    /// Counting of attempts by the listening loop (per-IP limit).
    pub(crate) attempts: mpsc::Sender<AttemptEvent>,
    /// Signal to the mirror file after a configuration change.
    pub(crate) mirror: MirrorLink,
    /// Files of the messages: contents on the disk, parts being received.
    pub(crate) files: Files,
    /// Asks the retention task for a pass (F258).
    pub(crate) retention: crate::cleanup::RetentionTrigger,
    /// The source of the GIFs: the library of the server (F248).
    pub(crate) gifs: crate::gifs::Library,
    /// Who sets the total quota: the admins or the environment (F271).
    pub(crate) total_quota: crate::files::TotalQuota,
    /// Where the chat asks the link previews (F381).
    pub(crate) previews: crate::link_preview::Previews,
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
    /// An address tries to enter as the music program: counted apart from the
    /// others, success or not (F545).
    Music {
        /// Address of the program.
        ip: IpAddr,
        /// May it try?
        reply: oneshot::Sender<bool>,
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

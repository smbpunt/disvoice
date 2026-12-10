//! T76 PROTOTYPE (throwaway, branch `proto/v1.6`): one TLS port that serves
//! either the WebSocket session or HTTP file transfers.
//!
//! Not an example of its own: this folder is compiled into the server library
//! through a temporary `#[path]` in `src/net/mod.rs`, so that the real
//! listener, the real TLS accept and the real sessions go through it.
//!
//! Selected at runtime by environment variables (read once at startup):
//! - `DISVOICE_PROTO_TRACK`: `a` (hyper, default) or `b` (httparse, hand-written);
//! - `DISVOICE_PROTO_WRITER`: `tokio` (`tokio::fs::File`, default) or
//!   `blocking` (one `spawn_blocking` writer per upload, fed by a channel);
//! - `DISVOICE_PROTO_HEADER_TIMEOUT_MS` (default 10 000) and
//!   `DISVOICE_PROTO_BODY_TIMEOUT_MS` (default 30 000).
//!
//! The token of a session is `hex(sha256("disvoice-t76" + nickname))`: the
//! prototype has no protocol 6 `welcome.file_token` to hand it out. The
//! announced size of upload `<id>` is read from `<data>/proto/uploads/<id>`
//! (written by the bench, standing for `begin_upload`).

mod files;
#[cfg(feature = "proto-hyper")]
mod track_a;
mod track_b;

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};
use tokio_rustls::server::TlsStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

/// Largest request head accepted (protocol 6: `431` beyond 8 KiB).
pub(crate) const MAX_HEAD_BYTES: usize = 8 * 1024;
/// Simultaneous transfers of one session (protocol 6: `503` beyond).
const MAX_TRANSFERS_PER_SESSION: usize = 4;
/// Size of a read from the disk or from the socket.
const CHUNK: usize = 64 * 1024;

/// Byte stream after TLS, whatever the track.
pub(crate) trait Io: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Io for T {}
/// Boxed stream: the WebSocket type no longer depends on the track.
pub(crate) type BoxedIo = Box<dyn Io>;

/// What became of a connection.
#[allow(clippy::large_enum_variant)]
pub(crate) enum Routed {
    /// Upgraded to WebSocket: the existing session takes over.
    WebSocket(WebSocketStream<BoxedIo>),
    /// HTTP request(s) served, connection closed.
    Http,
}

/// Is the address currently blocked by the per-IP limiter?
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Admission {
    /// Normal connection.
    Open,
    /// Blocked address: WebSocket still opened (to send `too_many_attempts`),
    /// HTTP answered `429`.
    Blocked,
}

/// Reports a refused token to the per-IP limiter.
pub(crate) type BadToken = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Copy, Debug)]
enum Track {
    #[cfg(feature = "proto-hyper")]
    A,
    B,
}

/// How upload bytes reach the disk.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Writer {
    /// `tokio::fs::File::write_all` per chunk.
    TokioFs,
    /// A `spawn_blocking` thread per upload, fed by a bounded channel.
    Blocking,
}

/// Settings and shared state of the router.
pub(crate) struct Settings {
    track: Track,
    pub(crate) writer: Writer,
    pub(crate) header_timeout: Duration,
    pub(crate) body_timeout: Duration,
    pub(crate) ws_config: WebSocketConfig,
    pub(crate) tmp_dir: PathBuf,
    pub(crate) files_dir: PathBuf,
    uploads_dir: PathBuf,
    registry: Registry,
}

fn env_ms(name: &str, default: u64) -> Duration {
    let ms = std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default);
    Duration::from_millis(ms)
}

impl Settings {
    /// Reads the environment and prepares the folders.
    pub(crate) fn from_env(data_dir: &Path, ws_config: WebSocketConfig) -> Self {
        let track = match std::env::var("DISVOICE_PROTO_TRACK").as_deref() {
            Ok("b") => Track::B,
            #[cfg(feature = "proto-hyper")]
            _ => Track::A,
            #[cfg(not(feature = "proto-hyper"))]
            _ => Track::B,
        };
        let writer = match std::env::var("DISVOICE_PROTO_WRITER").as_deref() {
            Ok("blocking") => Writer::Blocking,
            _ => Writer::TokioFs,
        };
        let files_dir = data_dir.join("files");
        let tmp_dir = files_dir.join("tmp");
        let uploads_dir = data_dir.join("proto").join("uploads");
        for dir in [&tmp_dir, &uploads_dir] {
            if let Err(error) = std::fs::create_dir_all(dir) {
                tracing::error!("t76: cannot create {}: {error}", dir.display());
            }
        }
        tracing::info!("t76 router: track {track:?}, writer {writer:?}");
        Self {
            track,
            writer,
            header_timeout: env_ms("DISVOICE_PROTO_HEADER_TIMEOUT_MS", 10_000),
            body_timeout: env_ms("DISVOICE_PROTO_BODY_TIMEOUT_MS", 30_000),
            ws_config,
            tmp_dir,
            files_dir,
            uploads_dir,
            registry: Registry::default(),
        }
    }

    /// Registers an authenticated WebSocket session; dropping the guard
    /// revokes its token and aborts its transfers.
    pub(crate) fn register(self: &Arc<Self>, nickname: &str) -> SessionGuard {
        let token = token_for(nickname);
        let (closed, _) = watch::channel(());
        let entry = SessionEntry {
            closed,
            slots: Arc::new(Semaphore::new(MAX_TRANSFERS_PER_SESSION)),
        };
        if let Ok(mut sessions) = self.registry.sessions.lock() {
            sessions.insert(token.clone(), entry);
        }
        SessionGuard {
            settings: Arc::clone(self),
            token,
        }
    }

    /// Announced size of an upload, if it exists.
    pub(crate) async fn announced(&self, upload_id: u64) -> Option<u64> {
        let text = tokio::fs::read_to_string(self.uploads_dir.join(upload_id.to_string()))
            .await
            .ok()?;
        text.trim().parse().ok()
    }
}

/// Token of a session in the prototype.
pub(crate) fn token_for(nickname: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"disvoice-t76");
    hasher.update(nickname.as_bytes());
    hex::encode(hasher.finalize())
}

#[derive(Default)]
struct Registry {
    sessions: Mutex<HashMap<String, SessionEntry>>,
}

struct SessionEntry {
    closed: watch::Sender<()>,
    slots: Arc<Semaphore>,
}

/// Live registration of a session.
pub(crate) struct SessionGuard {
    settings: Arc<Settings>,
    token: String,
}

impl Drop for SessionGuard {
    fn drop(&mut self) {
        if let Ok(mut sessions) = self.settings.registry.sessions.lock() {
            // Dropping the sender wakes every transfer of the session.
            sessions.remove(&self.token);
        }
    }
}

/// Right to transfer, held for the duration of one request.
pub(crate) struct Grant {
    /// Fails (`changed()` returns `Err`) when the session closes.
    pub(crate) closed: watch::Receiver<()>,
    _slot: OwnedSemaphorePermit,
}

/// Why a request is refused before its body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    BadRequest,
    Unauthorized,
    NotFound,
    MethodNotAllowed,
    Conflict,
    LengthRequired,
    PayloadTooLarge,
    TooManyRequests,
    HeadTooLarge,
    Busy,
}

impl Refusal {
    pub(crate) fn status(self) -> u16 {
        match self {
            Refusal::BadRequest => 400,
            Refusal::Unauthorized => 401,
            Refusal::NotFound => 404,
            Refusal::MethodNotAllowed => 405,
            Refusal::Conflict => 409,
            Refusal::LengthRequired => 411,
            Refusal::PayloadTooLarge => 413,
            Refusal::TooManyRequests => 429,
            Refusal::HeadTooLarge => 431,
            Refusal::Busy => 503,
        }
    }
}

/// Checks the bearer token. In the real server this is a question to the hub
/// (token → user and session), then to `rights` for the file.
pub(crate) fn authorize(
    settings: &Settings,
    authorization: Option<&[u8]>,
    on_bad_token: &BadToken,
) -> Result<Grant, Refusal> {
    let token = authorization
        .and_then(|value| value.strip_prefix(b"Bearer "))
        .and_then(|value| std::str::from_utf8(value).ok());
    let found = token.and_then(|token| {
        let sessions = settings.registry.sessions.lock().ok()?;
        let entry = sessions.get(token)?;
        Some((entry.closed.subscribe(), Arc::clone(&entry.slots)))
    });
    let Some((closed, slots)) = found else {
        on_bad_token();
        return Err(Refusal::Unauthorized);
    };
    let slot = slots.try_acquire_owned().map_err(|_| Refusal::Busy)?;
    Ok(Grant {
        closed,
        _slot: slot,
    })
}

/// Route of a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    Upload(u64),
    File(u64),
}

/// Parses the method and path of a file request.
pub(crate) fn target(method: &str, path: &str) -> Result<Target, Refusal> {
    let id = |rest: &str| -> Option<u64> {
        if rest.is_empty() || rest.len() > 19 || !rest.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        rest.parse().ok().filter(|id| *id > 0)
    };
    let (prefix, wanted) = if let Some(rest) = path.strip_prefix("/uploads/") {
        (id(rest), "PUT")
    } else if let Some(rest) = path.strip_prefix("/files/") {
        (id(rest), "GET")
    } else {
        return Err(Refusal::NotFound);
    };
    let Some(number) = prefix else {
        return Err(Refusal::NotFound);
    };
    if method != wanted {
        return Err(Refusal::MethodNotAllowed);
    }
    Ok(if wanted == "PUT" {
        Target::Upload(number)
    } else {
        Target::File(number)
    })
}

/// Routes a connection, after the TLS accept.
pub(crate) async fn route(
    tls: TlsStream<TcpStream>,
    settings: Arc<Settings>,
    admission: Admission,
    ip: IpAddr,
    on_bad_token: BadToken,
) -> Routed {
    let io: BoxedIo = Box::new(tls);
    tracing::trace!("t76: routing a connection from {ip}");
    match settings.track {
        #[cfg(feature = "proto-hyper")]
        Track::A => track_a::route(io, settings, admission, on_bad_token).await,
        Track::B => track_b::route(io, settings, admission, on_bad_token).await,
    }
}

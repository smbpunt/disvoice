//! What the file transfers need from a connection (F229, F230): where the
//! server is, the certificate pinned, the session token, and a signal that
//! falls with the session, so that no transfer outlives it nor retries with
//! its token (each refused token counts as a failed attempt for the
//! server's per-address limit).

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use disvoice_protocol::{
    BeginUpload, ClientMessage, FileRequest, FileToken, UploadId, UploadSpec, UploadTarget,
};
use tokio::sync::{oneshot, watch};

use super::events::{RequestError, ServerId};
use super::link::LinkCommand;
use super::{ConnectionStatus, ServerManager};
use crate::address::ServerAddress;
use crate::fingerprint::Fingerprint;

/// Access of the open session to the files of its server.
#[derive(Clone)]
pub(crate) struct FileAccess {
    /// Same host and port as the WebSocket (F229).
    pub(crate) address: ServerAddress,
    /// Certificate presented by this session: the transfers pin it.
    pub(crate) fingerprint: Fingerprint,
    /// Token of the session, sent in `Authorization` only.
    pub(crate) token: FileToken,
    /// Falls when the session ends.
    pub(crate) life: SessionLife,
}

impl fmt::Debug for FileAccess {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileAccess")
            .field("address", &self.address)
            .field("token", &self.token)
            .field("over", &self.life.is_over())
            .finish()
    }
}

/// Held by the connection for as long as its session lives.
pub(crate) struct SessionHold {
    closed: watch::Sender<()>,
    revoked: Arc<watch::Sender<bool>>,
}

impl SessionHold {
    /// A new session.
    pub(crate) fn new() -> Self {
        Self {
            closed: watch::channel(()).0,
            revoked: Arc::new(watch::channel(false).0),
        }
    }

    /// Signal of this session's end.
    pub(crate) fn life(&self) -> SessionLife {
        SessionLife {
            closed: self.closed.subscribe(),
            revoked: Arc::clone(&self.revoked),
        }
    }
}

/// End of a session, seen from a transfer: the connection closed, or its
/// token refused once (`401`), which ends every transfer of the session
/// and lets no new one start before the next `welcome`.
#[derive(Clone)]
pub(crate) struct SessionLife {
    closed: watch::Receiver<()>,
    revoked: Arc<watch::Sender<bool>>,
}

impl SessionLife {
    /// Has the session ended, or its token been refused?
    pub(crate) fn is_over(&self) -> bool {
        self.closed.has_changed().is_err() || *self.revoked.borrow()
    }

    /// The server refused the token: no transfer of this session goes on.
    pub(crate) fn revoke(&self) {
        self.revoked.send_replace(true);
    }

    /// Resolves when the session ends or its token is refused.
    pub(crate) fn ended(&self) -> impl Future<Output = ()> + Send + 'static {
        let mut closed = self.closed.clone();
        let mut revoked = self.revoked.subscribe();
        async move {
            let refused = async move {
                let _ = revoked.wait_for(|revoked| *revoked).await;
            };
            tokio::select! {
                () = async { while closed.changed().await.is_ok() {} } => {}
                () = refused => {}
            }
        }
    }
}

/// Expected `upload_ready` of a `begin_upload`: the upload's identifier, or
/// the server's refusal.
#[derive(Debug)]
pub(crate) struct PendingUpload(pub(super) oneshot::Receiver<Result<UploadId, RequestError>>);

#[cfg(test)]
impl PendingUpload {
    /// An expected upload and the sender that answers it (tests).
    pub(crate) fn channel() -> (oneshot::Sender<Result<UploadId, RequestError>>, Self) {
        let (answer, pending) = oneshot::channel();
        (answer, Self(pending))
    }
}

impl Future for PendingUpload {
    type Output = Result<UploadId, RequestError>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.0)
            .poll(cx)
            .map(|answer| answer.unwrap_or(Err(RequestError::Interrupted)))
    }
}

impl ServerManager {
    /// Access to the files of the server's open session; `None` while it
    /// is not connected.
    pub(crate) fn file_access(&self, id: ServerId) -> Option<FileAccess> {
        let entry = self.servers.get(&id)?;
        let access = entry.files.as_ref()?;
        (entry.status == ConnectionStatus::Connected && !access.life.is_over())
            .then(|| access.clone())
    }

    /// Is the file session of the server open (see [`Self::file_access`])?
    pub(crate) fn files_open(&self, id: ServerId) -> bool {
        self.servers.get(&id).is_some_and(|entry| {
            entry.status == ConnectionStatus::Connected
                && entry
                    .files
                    .as_ref()
                    .is_some_and(|access| !access.life.is_over())
        })
    }

    /// Asks the server to receive a file (`begin_upload`); the returned
    /// future gives the upload of its `upload_ready`, or the refusal
    /// (size, right, quota), without holding the manager.
    pub(crate) fn begin_upload(
        &self,
        id: ServerId,
        target: UploadTarget,
        file: UploadSpec,
    ) -> Result<PendingUpload, RequestError> {
        let entry = self.servers.get(&id).ok_or(RequestError::UnknownServer)?;
        let request = BeginUpload::new(target, file).map_err(|_| RequestError::Inconsistent)?;
        let message = ClientMessage::Files(FileRequest::BeginUpload(request));
        let (reply, answer) = oneshot::channel();
        if !entry.link.send(LinkCommand::BeginUpload { message, reply }) {
            return Err(RequestError::NotConnected);
        }
        Ok(PendingUpload(answer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_life_ends_with_its_hold() {
        let hold = SessionHold::new();
        let life = hold.life();
        assert!(!life.is_over());
        let ended = life.ended();
        drop(hold);
        ended.await;
        assert!(life.is_over());
    }

    #[tokio::test]
    async fn a_refused_token_ends_every_transfer_of_the_session() {
        let hold = SessionHold::new();
        let (life, other) = (hold.life(), hold.life());
        let ended = other.ended();
        life.revoke();
        ended.await;
        assert!(other.is_over());
        assert!(!SessionHold::new().life().is_over(), "the next session");
    }

    /// A grant nobody awaits any more is cancelled at once: ten dropped
    /// requests leave no upload pending on a real server (more than ten
    /// would be refused). A file announced as a profile picture is not sent
    /// at all: a local error, not a refusal of the server.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_grant_nobody_awaits_is_cancelled() {
        const OPEN_DEFAULTS: &str = include_str!("../../../server/tests/open_defaults.toml");
        let data = tempfile::tempdir().unwrap();
        let config = disvoice_server::Config::from_toml(
            &format!("name = \"F\"\nmax_users = 10\n\
             {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n\
             [[channels]]\nname = \"accueil\"\ntype = \"text\"\n"),
        )
        .unwrap();
        let options = disvoice_server::ServerOptions::new(config, data.path().to_path_buf());
        let server = disvoice_server::start(options).await.unwrap();
        let (mut manager, dir) = live::member();
        let channel = live::connect(&mut manager, &server).await;
        let (id, _) = manager
            .servers()
            .next()
            .map(|(id, at)| (id, at.clone()))
            .unwrap();
        let inconsistent = manager.begin_upload(id, UploadTarget::Avatar, live::spec());
        assert!(matches!(inconsistent, Err(RequestError::Inconsistent)));
        for _ in 0..10 {
            drop(manager.begin_upload(id, live::target(channel), live::spec()));
        }
        let deadline = tokio::time::Instant::now() + live::WAIT;
        loop {
            let pending = manager.begin_upload(id, live::target(channel), live::spec());
            let granted = live::drive(&mut manager, pending.unwrap()).await;
            if granted.is_ok() {
                break;
            }
            assert!(tokio::time::Instant::now() < deadline, "{granted:?}");
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        drop(dir);
        server.shutdown().await;
    }
}

#[cfg(test)]
#[path = "files_live.rs"]
mod live;

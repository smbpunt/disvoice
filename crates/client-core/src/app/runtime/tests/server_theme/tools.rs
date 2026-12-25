//! An admin who gives themes to a real server, and a transport that counts what
//! a member downloads.

use std::future::Future;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use disvoice_protocol::{
    AvatarId, BackgroundDimensions, BackgroundFormat, ClientMessage, FileName, FileSize,
    MessageBody, Nickname, OutgoingContent, ThemeId, ThemeRequest, ThemeValues, UploadContent,
    UploadSpec, UploadTarget,
};
use disvoice_server::RunningServer;
use futures_util::future::BoxFuture;
use tempfile::TempDir;

use super::super::{Client, WAIT};
use crate::address::ServerAddress;
use crate::app::audio_prefs::AudioPrefs;
use crate::app::themes::samples::SIDES;
use crate::app::themes::server::{ServerCopy, disk};
use crate::connection::ConnectRequest;
use crate::files::transfer::{
    Content, FileTransport, HttpTransport, Incoming, Progress, Remote, TransferError, UploadPart,
};
use crate::identity::Identity;
use crate::known_servers::KnownServers;
use crate::presence::FakeIdle;
use crate::servers::{FileAccess, ManagerOptions, ServerId, ServerManager};

/// The real transport, that remembers what was downloaded.
#[derive(Clone, Default)]
pub(super) struct Spy {
    real: HttpTransport,
    downloads: Arc<Mutex<Vec<Remote>>>,
}

impl Spy {
    pub(super) fn downloads(&self) -> Vec<Remote> {
        let downloads = self.downloads.lock();
        downloads.unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl FileTransport for Spy {
    fn upload(
        &self,
        access: FileAccess,
        part: UploadPart,
        content: Content,
        progress: Progress,
    ) -> BoxFuture<'static, Result<(), TransferError>> {
        self.real.upload(access, part, content, progress)
    }

    fn download(
        &self,
        access: FileAccess,
        remote: Remote,
        size: u64,
    ) -> BoxFuture<'static, Result<Incoming, TransferError>> {
        let downloads = self.downloads.lock();
        let mut downloads = downloads.unwrap_or_else(PoisonError::into_inner);
        downloads.push(remote.clone());
        self.real.download(access, remote, size)
    }

    fn thumbnail(
        &self,
        access: FileAccess,
        remote: Remote,
    ) -> BoxFuture<'static, Result<Incoming, TransferError>> {
        self.real.thumbnail(access, remote)
    }

    fn photo(
        &self,
        access: FileAccess,
        avatar: AvatarId,
    ) -> BoxFuture<'static, Result<Incoming, TransferError>> {
        self.real.photo(access, avatar)
    }
}

/// Launches a member on this folder, its transfers through `transport`.
pub(super) async fn launch<T>(dir: TempDir, transport: &T) -> Client
where
    T: FileTransport + Clone + 'static,
{
    let idle = Box::new(FakeIdle::unsupported());
    let transport = Arc::new(transport.clone());
    let prefs = AudioPrefs::default();
    Client::start(dir, prefs, (None, None), transport, (idle, None)).await
}

/// `fetch_server_theme` sent by this client since the last call.
pub(super) fn requests(client: &Client) -> usize {
    let asked = ClientMessage::Theme(ThemeRequest::FetchServerTheme);
    let sent = client.app.sent().take_messages();
    sent.iter().filter(|message| **message == asked).count()
}

/// A copy of the client folder, that another launch can use.
pub(super) fn copied(from: &Path) -> TempDir {
    super::super::server_photo::copied(from)
}

/// The copy of the theme of this server in the folder of a client that runs.
/// Read apart: the reading of a launch erases what it does not know, a file
/// being written included.
pub(super) fn kept(folder: &Path, address: &ServerAddress) -> Option<ServerCopy> {
    let apart = tempfile::tempdir().unwrap();
    std::fs::create_dir(apart.path().join(disk::FOLDER)).unwrap();
    let read = disk::path(apart.path(), address);
    std::fs::copy(disk::path(folder, address), read).ok()?;
    disk::load(apart.path(), std::slice::from_ref(address)).remove(address)
}

/// Waits for what no screen shows.
pub(super) async fn eventually(what: &str, holds: impl Fn() -> bool) {
    let deadline = tokio::time::Instant::now() + WAIT;
    while !holds() {
        assert!(tokio::time::Instant::now() < deadline, "expected: {what}");
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

/// The admin of a server, without an interface.
pub(super) struct Admin {
    manager: ServerManager,
    server: ServerId,
    _dir: TempDir,
}

impl Admin {
    pub(super) async fn connect(server: &RunningServer) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
        let known = KnownServers::load(dir.path()).unwrap();
        let (mut manager, _voice) =
            ServerManager::new(Arc::new(identity), known, ManagerOptions::default());
        let request = ConnectRequest {
            address: ServerAddress::new("127.0.0.1", server.local_addr().port()).unwrap(),
            nickname: Nickname::new("admin").unwrap(),
            password: None,
        };
        let id = manager.add_server(request).unwrap();
        let mut admin = Self {
            manager,
            server: id,
            _dir: dir,
        };
        admin.until(|manager| manager.files_open(id)).await;
        let token = server.admin_token().expect("first-start token");
        admin.ask(ClientMessage::RedeemAdminToken { token }).await;
        admin
    }

    /// Reads the events until this holds.
    async fn until(&mut self, holds: impl Fn(&ServerManager) -> bool) {
        let reading = async {
            while !holds(&self.manager) {
                self.manager.next_event().await.unwrap();
            }
        };
        tokio::time::timeout(WAIT, reading).await.unwrap();
    }

    /// Reads the events until `step` is over.
    async fn drive<T>(&mut self, step: impl Future<Output = T>) -> T {
        tokio::pin!(step);
        let driving = async {
            loop {
                tokio::select! {
                    out = &mut step => return out,
                    _ = self.manager.next_event() => {}
                }
            }
        };
        tokio::time::timeout(WAIT, driving).await.unwrap()
    }

    async fn ask(&mut self, message: ClientMessage) {
        let pending = self.manager.submit(self.server, message).unwrap();
        self.drive(pending).await.unwrap();
    }

    fn theme(&self) -> Option<ThemeId> {
        self.manager.state(self.server)?.server_theme()
    }

    /// Gives the server this theme, with this PNG of [`SIDES`] if any.
    pub(super) async fn give(&mut self, values: &str, image: Option<&[u8]>) -> ThemeId {
        let former = self.theme();
        let background = match image {
            None => None,
            Some(bytes) => Some(self.upload(bytes).await),
        };
        self.ask(ClientMessage::Theme(ThemeRequest::SetServerTheme {
            values: ThemeValues::new(values).unwrap(),
            background,
        }))
        .await;
        let server = self.server;
        let theme = |manager: &ServerManager| manager.state(server)?.server_theme();
        self.until(|manager| theme(manager).is_some_and(|theme| Some(theme) != former))
            .await;
        self.theme().unwrap()
    }

    async fn upload(&mut self, bytes: &[u8]) -> disvoice_protocol::UploadId {
        let spec = UploadSpec {
            name: FileName::new("fond").unwrap(),
            size: FileSize::new(bytes.len() as u64).unwrap(),
            content: UploadContent::Background {
                format: BackgroundFormat::Png,
                dimensions: BackgroundDimensions::new(SIDES.0.into(), SIDES.1.into()).unwrap(),
            },
        };
        let target = UploadTarget::ThemeBackground;
        let begun = self.manager.begin_upload(self.server, target, spec);
        let upload = self.drive(begun.unwrap()).await.unwrap();
        let access = self.manager.file_access(self.server).unwrap();
        let sent = HttpTransport::default().upload(
            access,
            UploadPart::File(upload),
            Content::Memory(bytes.into()),
            Progress::default(),
        );
        sent.await.unwrap();
        upload
    }

    pub(super) async fn remove(&mut self) {
        let request = ClientMessage::Theme(ThemeRequest::RemoveServerTheme);
        self.ask(request).await;
    }

    /// Writes in the first channel.
    pub(super) async fn say(&mut self, text: &str) {
        let channel = self.manager.state(self.server).unwrap().channels()[0].id;
        self.ask(ClientMessage::SendMessage {
            channel_id: channel,
            content: OutgoingContent::text(MessageBody::new(text).unwrap()),
            reply_to: None,
        })
        .await;
    }

    pub(super) async fn leave(self) {
        self.manager.shutdown().await;
    }
}
